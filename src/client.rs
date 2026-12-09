use std::fmt;
use std::io;
use std::os::fd::OwnedFd;
use std::path::PathBuf;

use thiserror::Error;

use crate::descriptor::{DescriptorError, SealedDescriptor};
use crate::protocol::{
    BROWSER_FILL_REQUEST_ID, BrokerErrorCode, LIST_SESSION_GRANTS_REQUEST_ID,
    MYSQL_CONFIG_REQUEST_ID, PROTOCOL_VERSION, ProtocolRequest, ProtocolResponse,
    REVOKE_SESSION_GRANT_REQUEST_ID, ResponsePayload, SIMPLEFIN_TOKEN_REQUEST_ID, SessionGrant,
    UNLOCK_REQUEST_ID,
};
use crate::transport::{read_framed_response, read_plain_response, send_request};

pub const DEFAULT_SOCKET_PATH: &str = "/run/secrets-broker/broker.sock";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TransportStage {
    Connect,
    Send,
    Receive,
}

impl fmt::Display for TransportStage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
            Self::Connect => "connect",
            Self::Send => "send",
            Self::Receive => "receive",
        };
        formatter.write_str(label)
    }
}

#[derive(Debug, Error)]
pub enum ClientError {
    #[error("broker transport failed during {stage}")]
    Transport {
        stage: TransportStage,
        #[source]
        source: io::Error,
    },
    #[error("invalid broker response")]
    Protocol,
    #[error("broker access is locked")]
    Locked,
    #[error("broker approval was denied")]
    ApprovalDenied,
    #[error("broker rejected request: {0}")]
    Rejected(BrokerErrorCode),
    #[error("invalid broker descriptor")]
    InvalidDescriptor(#[source] DescriptorError),
}

impl ClientError {
    pub(crate) fn transport(stage: TransportStage, source: io::Error) -> Self {
        Self::Transport { stage, source }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScopeChange {
    pub scopes: Vec<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BrowserFillResult {
    pub filled_count: usize,
}

pub struct Client {
    socket: PathBuf,
}

impl Client {
    #[must_use]
    pub fn new(socket: impl Into<PathBuf>) -> Self {
        Self {
            socket: socket.into(),
        }
    }

    #[must_use]
    pub fn default_socket() -> Self {
        Self::new(DEFAULT_SOCKET_PATH)
    }

    /// Requests human approval for one explicit broker scope.
    ///
    /// # Errors
    ///
    /// Returns a transport or protocol error, a typed broker rejection, or an approval denial.
    pub fn unlock(&self, scope: &str) -> Result<ScopeChange, ClientError> {
        let request = ProtocolRequest::unlock(scope);
        let encoded = encode_request(&request)?;
        let stream = send_request(&self.socket, &encoded)?;
        let encoded_response = read_plain_response(stream)?;
        let payload = decode_response(&encoded_response, UNLOCK_REQUEST_ID)?;

        match payload {
            ResponsePayload::Unlocked { scopes } => Ok(ScopeChange { scopes }),
            ResponsePayload::Error(error) => Err(map_broker_error(error.code)),
            _ => Err(ClientError::Protocol),
        }
    }

    /// Lists approved session scopes for a root session. Requires the verified Pi server peer.
    ///
    /// # Errors
    ///
    /// Returns a transport/protocol error or typed broker rejection.
    pub fn list_session_grants(&self, root_ref: &str) -> Result<Vec<SessionGrant>, ClientError> {
        let request = ProtocolRequest::list_session_grants(root_ref);
        let payload = self.plain_request(&request, LIST_SESSION_GRANTS_REQUEST_ID)?;
        match payload {
            ResponsePayload::SessionGrants { grants } => Ok(grants),
            ResponsePayload::Error(error) => Err(map_broker_error(error.code)),
            _ => Err(ClientError::Protocol),
        }
    }

    /// Revokes one approved scope, or all scopes when `scope` is `None`.
    /// Requires the verified Pi server peer.
    ///
    /// # Errors
    ///
    /// Returns a transport/protocol error or typed broker rejection.
    pub fn revoke_session_grant(
        &self,
        root_ref: &str,
        scope: Option<&str>,
    ) -> Result<ScopeChange, ClientError> {
        let request = ProtocolRequest::revoke_session_grant(root_ref, scope);
        let payload = self.plain_request(&request, REVOKE_SESSION_GRANT_REQUEST_ID)?;
        match payload {
            ResponsePayload::SessionGrantRevoked { scopes } => Ok(ScopeChange { scopes }),
            ResponsePayload::Error(error) => Err(map_broker_error(error.code)),
            _ => Err(ClientError::Protocol),
        }
    }

    fn plain_request(
        &self,
        request: &ProtocolRequest<'_>,
        request_id: &str,
    ) -> Result<ResponsePayload, ClientError> {
        let encoded = encode_request(request)?;
        let stream = send_request(&self.socket, &encoded)?;
        let encoded_response = read_plain_response(stream)?;
        decode_response(&encoded_response, request_id)
    }

    /// Requests one sealed `MariaDB` client configuration descriptor.
    ///
    /// # Errors
    ///
    /// Returns a transport or protocol error, a typed broker rejection, or descriptor validation
    /// failure.
    pub fn request_mysql_config(&self, scope: &str) -> Result<SealedDescriptor, ClientError> {
        let request = ProtocolRequest::mysql_config(scope);
        let encoded = encode_request(&request)?;
        let stream = send_request(&self.socket, &encoded)?;
        let (encoded_response, descriptors) = read_framed_response(&stream)?;
        let payload = decode_response(&encoded_response, MYSQL_CONFIG_REQUEST_ID)?;
        validate_descriptor_response(payload, descriptors, DescriptorOperation::MysqlConfig)
    }

    /// Requests one sealed `SimpleFIN` access-token descriptor.
    ///
    /// The broker's fixed `simplefin_token` wire operation is parameterless.
    ///
    /// # Errors
    ///
    /// Returns a transport or protocol error, a typed broker rejection, or descriptor validation
    /// failure.
    pub fn request_simplefin_token(&self) -> Result<SealedDescriptor, ClientError> {
        let request = ProtocolRequest::simplefin_token();
        let encoded = encode_request(&request)?;
        let stream = send_request(&self.socket, &encoded)?;
        let (encoded_response, descriptors) = read_framed_response(&stream)?;
        let payload = decode_response(&encoded_response, SIMPLEFIN_TOKEN_REQUEST_ID)?;
        validate_descriptor_response(payload, descriptors, DescriptorOperation::SimplefinToken)
    }

    /// Requests broker-mediated filling of the registered browser credential.
    ///
    /// # Errors
    ///
    /// Returns a transport or protocol error, or a typed broker rejection.
    pub fn request_browser_fill(
        &self,
        scope: &str,
        target_id: &str,
    ) -> Result<BrowserFillResult, ClientError> {
        let request = ProtocolRequest::browser_fill(scope, target_id);
        let encoded = encode_request(&request)?;
        let stream = send_request(&self.socket, &encoded)?;
        let encoded_response = read_plain_response(stream)?;
        let payload = decode_response(&encoded_response, BROWSER_FILL_REQUEST_ID)?;

        match payload {
            ResponsePayload::BrowserFilled { filled_count } => {
                Ok(BrowserFillResult { filled_count })
            }
            ResponsePayload::Error(error) => Err(map_broker_error(error.code)),
            _ => Err(ClientError::Protocol),
        }
    }
}

fn encode_request(request: &ProtocolRequest<'_>) -> Result<Vec<u8>, ClientError> {
    rmp_serde::to_vec_named(request).map_err(|_| ClientError::Protocol)
}

fn decode_response(
    encoded: &[u8],
    expected_request_id: &str,
) -> Result<ResponsePayload, ClientError> {
    let response: ProtocolResponse =
        rmp_serde::from_slice(encoded).map_err(|_| ClientError::Protocol)?;
    if response.version != PROTOCOL_VERSION || response.request_id != expected_request_id {
        return Err(ClientError::Protocol);
    }
    Ok(response.payload)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum DescriptorOperation {
    MysqlConfig,
    SimplefinToken,
}

fn validate_descriptor_response(
    payload: ResponsePayload,
    mut descriptors: Vec<OwnedFd>,
    expected_operation: DescriptorOperation,
) -> Result<SealedDescriptor, ClientError> {
    let fd_count = match (expected_operation, payload) {
        (DescriptorOperation::MysqlConfig, ResponsePayload::MysqlConfigReady { fd_count })
        | (
            DescriptorOperation::SimplefinToken,
            ResponsePayload::SimplefinTokenReady { fd_count },
        ) => fd_count,
        (_, ResponsePayload::Error(error)) if descriptors.is_empty() => {
            return Err(map_broker_error(error.code));
        }
        _ => return Err(ClientError::Protocol),
    };

    if fd_count != 1 || descriptors.len() != 1 {
        return Err(ClientError::Protocol);
    }

    let descriptor = descriptors.pop().ok_or(ClientError::Protocol)?;
    SealedDescriptor::new(descriptor).map_err(ClientError::InvalidDescriptor)
}

fn map_broker_error(code: BrokerErrorCode) -> ClientError {
    match code {
        BrokerErrorCode::Locked => ClientError::Locked,
        BrokerErrorCode::ApprovalDenied => ClientError::ApprovalDenied,
        other => ClientError::Rejected(other),
    }
}
