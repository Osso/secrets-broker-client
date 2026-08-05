use std::io::{IoSliceMut, Read, Write};
use std::mem::MaybeUninit;
use std::net::Shutdown;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::Path;

use rustix::net::{RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, ReturnFlags, recvmsg};

use crate::{ClientError, TransportStage};

const MAX_FRAME_SIZE: usize = 65_536;
const MAX_DESCRIPTOR_COUNT: usize = 8;

pub(crate) fn send_request(socket: &Path, payload: &[u8]) -> Result<UnixStream, ClientError> {
    if payload.len() > MAX_FRAME_SIZE {
        return Err(ClientError::Protocol);
    }

    let mut stream = UnixStream::connect(socket)
        .map_err(|source| ClientError::transport(TransportStage::Connect, source))?;
    stream
        .write_all(payload)
        .map_err(|source| ClientError::transport(TransportStage::Send, source))?;
    stream
        .shutdown(Shutdown::Write)
        .map_err(|source| ClientError::transport(TransportStage::Send, source))?;
    Ok(stream)
}

pub(crate) fn read_plain_response(stream: UnixStream) -> Result<Vec<u8>, ClientError> {
    let mut payload = Vec::new();
    stream
        .take((MAX_FRAME_SIZE + 1) as u64)
        .read_to_end(&mut payload)
        .map_err(|source| ClientError::transport(TransportStage::Receive, source))?;
    if payload.len() > MAX_FRAME_SIZE {
        return Err(ClientError::Protocol);
    }
    Ok(payload)
}

pub(crate) fn read_framed_response(
    stream: &UnixStream,
) -> Result<(Vec<u8>, Vec<OwnedFd>), ClientError> {
    let mut frame = Vec::new();
    let mut descriptors = Vec::new();

    loop {
        if let Some(expected_length) = expected_frame_length(&frame)? {
            if frame.len() > expected_length {
                return Err(ClientError::Protocol);
            }
            if frame.len() == expected_length {
                return Ok((frame.split_off(4), descriptors));
            }
        }

        let remaining = MAX_FRAME_SIZE + 4 - frame.len();
        let (bytes, received_descriptors) = receive_chunk(stream, remaining)?;
        frame.extend_from_slice(&bytes);
        descriptors.extend(received_descriptors);
    }
}

fn expected_frame_length(frame: &[u8]) -> Result<Option<usize>, ClientError> {
    let Some(prefix) = frame.get(..4) else {
        return Ok(None);
    };
    let payload_length = u32::from_be_bytes(prefix.try_into().unwrap()) as usize;
    if payload_length > MAX_FRAME_SIZE {
        return Err(ClientError::Protocol);
    }
    Ok(Some(payload_length + 4))
}

fn receive_chunk(
    stream: &UnixStream,
    buffer_length: usize,
) -> Result<(Vec<u8>, Vec<OwnedFd>), ClientError> {
    let mut bytes = vec![0_u8; buffer_length];
    let (received_length, flags, descriptors) = {
        let mut io = [IoSliceMut::new(&mut bytes)];
        let mut control_space =
            [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(MAX_DESCRIPTOR_COUNT))];
        let mut control = RecvAncillaryBuffer::new(&mut control_space);
        let received = recvmsg(stream, &mut io, &mut control, RecvFlags::CMSG_CLOEXEC)
            .map_err(|source| ClientError::transport(TransportStage::Receive, source.into()))?;
        let descriptors = control
            .drain()
            .flat_map(|message| match message {
                RecvAncillaryMessage::ScmRights(rights) => rights.collect::<Vec<_>>(),
                _ => Vec::new(),
            })
            .collect::<Vec<_>>();
        (received.bytes, received.flags, descriptors)
    };

    if received_length == 0 || flags.contains(ReturnFlags::CTRUNC) {
        return Err(ClientError::Protocol);
    }
    bytes.truncate(received_length);
    Ok((bytes, descriptors))
}
