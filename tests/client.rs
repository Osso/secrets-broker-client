use std::ffi::CString;
use std::fs;
use std::io::{IoSlice, Read, Write};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::thread;

use rustix::fs::{MemfdFlags, SealFlags, fcntl_add_seals, memfd_create};
use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
use secrets_broker_client::{
    BrokerErrorCode, BrowserFillResult, Client, ClientError, DescriptorError,
};
use serde::{Deserialize, Serialize};

const PROTOCOL_VERSION: u16 = 1;
const UNLOCK_REQUEST_ID: &str = "secrets-broker-client-unlock";
const MYSQL_REQUEST_ID: &str = "secrets-broker-client-mysql-config";
const SIMPLEFIN_REQUEST_ID: &str = "secrets-broker-client-simplefin-token";
const CURSEFORGE_REQUEST_ID: &str = "secrets-broker-client-curseforge-token";
const BROWSER_FILL_REQUEST_ID: &str = "secrets-broker-client-browser-fill";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    version: u16,
    #[serde(rename = "request_id")]
    id: String,
    operation: RequestOperation,
}

#[derive(Deserialize)]
#[serde(tag = "type", content = "parameters", rename_all = "snake_case")]
enum RequestOperation {
    Unlock(ScopeRequest),
    MysqlConfig(MysqlConfig),
    SimplefinToken(SimplefinToken),
    CurseforgeToken(CurseforgeToken),
    BrowserFill(BrowserFill),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScopeRequest {
    scope: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MysqlConfig {
    scope: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SimplefinToken;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CurseforgeToken;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BrowserFill {
    scope: String,
    target_id: String,
}

#[derive(Serialize)]
#[serde(deny_unknown_fields)]
struct Response {
    version: u16,
    request_id: String,
    payload: ResponsePayload,
}

#[derive(Serialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
enum ResponsePayload {
    Unlocked { scopes: Vec<String> },
    MysqlConfigReady { fd_count: usize },
    SimplefinTokenReady { fd_count: usize },
    CurseforgeTokenReady { fd_count: usize },
    BrowserFilled { filled_count: usize },
    Error(ErrorResponse),
}

#[derive(Serialize)]
#[serde(deny_unknown_fields)]
struct ErrorResponse {
    code: ErrorCode,
    message: String,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum ErrorCode {
    ApprovalDenied,
    InvalidRequest,
    Locked,
    ProcessIdentity,
    ScopeNotFound,
    TargetMismatch,
    UnauthorizedConsumer,
    Unavailable,
}

fn spawn_server<F>(socket: &Path, respond: F) -> thread::JoinHandle<()>
where
    F: FnOnce(UnixStream, Request) + Send + 'static,
{
    let listener = UnixListener::bind(socket).unwrap();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut encoded = Vec::new();
        stream.read_to_end(&mut encoded).unwrap();
        let request = rmp_serde::from_slice(&encoded).unwrap();
        respond(stream, request);
    })
}

fn response(request_id: &str, payload: ResponsePayload) -> Response {
    Response {
        version: PROTOCOL_VERSION,
        request_id: request_id.to_string(),
        payload,
    }
}

fn spawn_server_with_encoded_request<F>(socket: &Path, respond: F) -> thread::JoinHandle<()>
where
    F: FnOnce(UnixStream, Vec<u8>) + Send + 'static,
{
    let listener = UnixListener::bind(socket).unwrap();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut encoded = Vec::new();
        stream.read_to_end(&mut encoded).unwrap();
        respond(stream, encoded);
    })
}

fn send_plain_response(mut stream: UnixStream, response: &Response) {
    let payload = rmp_serde::to_vec_named(response).unwrap();
    stream.write_all(&payload).unwrap();
}

fn send_framed_response(
    mut stream: UnixStream,
    response: &Response,
    descriptors: &[BorrowedFd<'_>],
) {
    let payload = rmp_serde::to_vec_named(response).unwrap();
    let mut frame = Vec::with_capacity(payload.len() + 4);
    let payload_length = u32::try_from(payload.len()).unwrap();
    frame.extend_from_slice(&payload_length.to_be_bytes());
    frame.extend_from_slice(&payload);

    let sent = if descriptors.is_empty() {
        0
    } else {
        let mut control_space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(8))];
        let mut control = SendAncillaryBuffer::new(&mut control_space);
        assert!(control.push(SendAncillaryMessage::ScmRights(descriptors)));
        sendmsg(
            &stream,
            &[IoSlice::new(&frame)],
            &mut control,
            SendFlags::NOSIGNAL,
        )
        .unwrap()
    };
    stream.write_all(&frame[sent..]).unwrap();
}

fn create_config_descriptor(sealed: bool) -> rustix::fd::OwnedFd {
    let descriptor = memfd_create(
        CString::new("secrets-broker-client-test")
            .unwrap()
            .as_c_str(),
        MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING,
    )
    .unwrap();
    fs::write(
        format!("/proc/self/fd/{}", descriptor.as_raw_fd()),
        b"[client]\npassword=descriptor-canary\n",
    )
    .unwrap();
    if sealed {
        fcntl_add_seals(
            &descriptor,
            SealFlags::WRITE | SealFlags::GROW | SealFlags::SHRINK | SealFlags::SEAL,
        )
        .unwrap();
    }
    descriptor
}

#[test]
fn browser_fill_sends_scope_and_target_without_credentials_and_returns_count() {
    let fixture = tempfile::tempdir().unwrap();
    let socket = fixture.path().join("broker.sock");
    let server = spawn_server_with_encoded_request(&socket, |mut stream, encoded| {
        for forbidden in [
            "username",
            "password",
            "credential",
            "access_token",
            "browser-secret",
        ] {
            assert!(
                !encoded
                    .windows(forbidden.len())
                    .any(|window| window == forbidden.as_bytes())
            );
        }

        let request: Request = rmp_serde::from_slice(&encoded).unwrap();
        assert_eq!(PROTOCOL_VERSION, request.version);
        assert_eq!(BROWSER_FILL_REQUEST_ID, request.id);
        let RequestOperation::BrowserFill(fill) = request.operation else {
            panic!("expected browser-fill request");
        };
        assert_eq!("browser:citi", fill.scope);
        assert_eq!("citi-login", fill.target_id);

        let response = response(
            BROWSER_FILL_REQUEST_ID,
            ResponsePayload::BrowserFilled { filled_count: 2 },
        );
        stream
            .write_all(&rmp_serde::to_vec_named(&response).unwrap())
            .unwrap();
    });

    let result = Client::new(&socket)
        .request_browser_fill("browser:citi", "citi-login")
        .unwrap();
    server.join().unwrap();

    assert_eq!(BrowserFillResult { filled_count: 2 }, result);
}

#[test]
fn browser_fill_redacts_locked_and_approval_denied_messages() {
    for (code, expected) in [
        (ErrorCode::Locked, ClientError::Locked),
        (ErrorCode::ApprovalDenied, ClientError::ApprovalDenied),
    ] {
        let fixture = tempfile::tempdir().unwrap();
        let socket = fixture.path().join("broker.sock");
        let server = spawn_server(&socket, move |stream, _request| {
            send_plain_response(
                stream,
                &response(
                    BROWSER_FILL_REQUEST_ID,
                    ResponsePayload::Error(ErrorResponse {
                        code,
                        message: "username=browser-secret".to_string(),
                    }),
                ),
            );
        });

        let error = Client::new(&socket)
            .request_browser_fill("browser:citi", "citi-login")
            .unwrap_err();
        server.join().unwrap();

        assert_eq!(expected.to_string(), error.to_string());
        assert!(!error.to_string().contains("browser-secret"));
        assert!(!error.to_string().contains("username"));
    }
}

#[test]
fn browser_fill_rejects_mismatched_response_identity() {
    let fixture = tempfile::tempdir().unwrap();
    let socket = fixture.path().join("broker.sock");
    let server = spawn_server(&socket, |stream, _request| {
        send_plain_response(
            stream,
            &response(
                "wrong-browser-fill-request",
                ResponsePayload::BrowserFilled { filled_count: 2 },
            ),
        );
    });

    let error = Client::new(&socket)
        .request_browser_fill("browser:citi", "citi-login")
        .unwrap_err();
    server.join().unwrap();

    assert!(matches!(error, ClientError::Protocol));
}

#[test]
fn unlock_sends_exact_scope_and_returns_authorized_scopes() {
    let fixture = tempfile::tempdir().unwrap();
    let socket = fixture.path().join("broker.sock");
    let server = spawn_server(&socket, |stream, request| {
        assert_eq!(PROTOCOL_VERSION, request.version);
        assert_eq!(UNLOCK_REQUEST_ID, request.id);
        let RequestOperation::Unlock(scope) = request.operation else {
            panic!("expected unlock request");
        };
        assert_eq!("mysql-gc:prod", scope.scope);
        send_plain_response(
            stream,
            &response(
                UNLOCK_REQUEST_ID,
                ResponsePayload::Unlocked {
                    scopes: vec!["mysql-gc:prod".to_string()],
                },
            ),
        );
    });

    let change = Client::new(&socket).unlock("mysql-gc:prod").unwrap();
    server.join().unwrap();

    assert_eq!(vec!["mysql-gc:prod"], change.scopes);
}

#[test]
fn mysql_config_receives_one_cloexec_sealed_descriptor() {
    let fixture = tempfile::tempdir().unwrap();
    let socket = fixture.path().join("broker.sock");
    let server = spawn_server(&socket, |stream, request| {
        assert_eq!(PROTOCOL_VERSION, request.version);
        assert_eq!(MYSQL_REQUEST_ID, request.id);
        let RequestOperation::MysqlConfig(config) = request.operation else {
            panic!("expected MySQL config request");
        };
        assert_eq!("mysql-gc:prod", config.scope);
        let descriptor = create_config_descriptor(true);
        send_framed_response(
            stream,
            &response(
                MYSQL_REQUEST_ID,
                ResponsePayload::MysqlConfigReady { fd_count: 1 },
            ),
            &[descriptor.as_fd()],
        );
    });

    let descriptor = Client::new(&socket)
        .request_mysql_config("mysql-gc:prod")
        .unwrap()
        .into_owned_fd();
    server.join().unwrap();

    let contents = fs::read(format!("/proc/self/fd/{}", descriptor.as_raw_fd())).unwrap();
    assert_eq!(
        b"[client]\npassword=descriptor-canary\n",
        contents.as_slice()
    );
}

#[test]
fn maps_locked_and_approval_denied_without_remote_messages() {
    for (code, expected) in [
        (ErrorCode::Locked, ClientError::Locked),
        (ErrorCode::ApprovalDenied, ClientError::ApprovalDenied),
    ] {
        let fixture = tempfile::tempdir().unwrap();
        let socket = fixture.path().join("broker.sock");
        let server = spawn_server(&socket, move |stream, _request| {
            send_framed_response(
                stream,
                &response(
                    MYSQL_REQUEST_ID,
                    ResponsePayload::Error(ErrorResponse {
                        code,
                        message: "password=remote-secret".to_string(),
                    }),
                ),
                &[],
            );
        });

        let error = Client::new(&socket)
            .request_mysql_config("mysql-gc:prod")
            .unwrap_err();
        server.join().unwrap();

        assert_eq!(expected.to_string(), error.to_string());
        assert!(!error.to_string().contains("remote-secret"));
    }
}

#[test]
fn maps_other_rejections_to_public_codes_without_remote_messages() {
    for (wire_code, expected_code) in [
        (ErrorCode::InvalidRequest, BrokerErrorCode::InvalidRequest),
        (ErrorCode::ProcessIdentity, BrokerErrorCode::ProcessIdentity),
        (ErrorCode::ScopeNotFound, BrokerErrorCode::ScopeNotFound),
        (ErrorCode::TargetMismatch, BrokerErrorCode::TargetMismatch),
        (
            ErrorCode::UnauthorizedConsumer,
            BrokerErrorCode::UnauthorizedConsumer,
        ),
        (ErrorCode::Unavailable, BrokerErrorCode::Unavailable),
    ] {
        let fixture = tempfile::tempdir().unwrap();
        let socket = fixture.path().join("broker.sock");
        let server = spawn_server(&socket, move |stream, _request| {
            send_plain_response(
                stream,
                &response(
                    UNLOCK_REQUEST_ID,
                    ResponsePayload::Error(ErrorResponse {
                        code: wire_code,
                        message: "credential=remote-secret".to_string(),
                    }),
                ),
            );
        });

        let error = Client::new(&socket).unlock("mysql-gc:prod").unwrap_err();
        server.join().unwrap();

        let ClientError::Rejected(actual_code) = error else {
            panic!("expected broker rejection");
        };
        assert_eq!(expected_code, actual_code);
        assert!(!actual_code.to_string().contains("remote-secret"));
    }
}

#[test]
fn rejects_unsealed_mysql_descriptor() {
    let fixture = tempfile::tempdir().unwrap();
    let socket = fixture.path().join("broker.sock");
    let server = spawn_server(&socket, |stream, _request| {
        let descriptor = create_config_descriptor(false);
        send_framed_response(
            stream,
            &response(
                MYSQL_REQUEST_ID,
                ResponsePayload::MysqlConfigReady { fd_count: 1 },
            ),
            &[descriptor.as_fd()],
        );
    });

    let error = Client::new(&socket)
        .request_mysql_config("mysql-gc:prod")
        .unwrap_err();
    server.join().unwrap();

    assert!(matches!(
        error,
        ClientError::InvalidDescriptor(DescriptorError::MissingSeals { .. })
    ));
}

#[test]
fn rejects_ready_response_without_exactly_one_descriptor() {
    let fixture = tempfile::tempdir().unwrap();
    let socket = fixture.path().join("broker.sock");
    let server = spawn_server(&socket, |stream, _request| {
        send_framed_response(
            stream,
            &response(
                MYSQL_REQUEST_ID,
                ResponsePayload::MysqlConfigReady { fd_count: 1 },
            ),
            &[],
        );
    });

    let error = Client::new(&socket)
        .request_mysql_config("mysql-gc:prod")
        .unwrap_err();
    server.join().unwrap();

    assert!(matches!(error, ClientError::Protocol));
}

#[test]
fn rejects_mismatched_response_version_and_request_id() {
    for (version, request_id) in [(2, MYSQL_REQUEST_ID), (1, "wrong-request")] {
        let fixture = tempfile::tempdir().unwrap();
        let socket = fixture.path().join("broker.sock");
        let server = spawn_server(&socket, move |stream, _request| {
            let response = Response {
                version,
                request_id: request_id.to_string(),
                payload: ResponsePayload::MysqlConfigReady { fd_count: 0 },
            };
            send_framed_response(stream, &response, &[]);
        });

        let error = Client::new(&socket)
            .request_mysql_config("mysql-gc:prod")
            .unwrap_err();
        server.join().unwrap();

        assert!(matches!(error, ClientError::Protocol));
    }
}

#[test]
fn simplefin_token_sends_exact_parameterless_wire_and_receives_one_sealed_descriptor() {
    let fixture = tempfile::tempdir().unwrap();
    let socket = fixture.path().join("broker.sock");
    let server = spawn_server(&socket, |stream, request| {
        assert_eq!(PROTOCOL_VERSION, request.version);
        assert_eq!(SIMPLEFIN_REQUEST_ID, request.id);
        let RequestOperation::SimplefinToken(SimplefinToken) = request.operation else {
            panic!("expected parameterless SimpleFIN token request");
        };
        let descriptor = create_config_descriptor(true);
        send_framed_response(
            stream,
            &response(
                SIMPLEFIN_REQUEST_ID,
                ResponsePayload::SimplefinTokenReady { fd_count: 1 },
            ),
            &[descriptor.as_fd()],
        );
    });

    let descriptor = Client::new(&socket)
        .request_simplefin_token()
        .unwrap()
        .into_owned_fd();
    server.join().unwrap();

    let contents = fs::read(format!("/proc/self/fd/{}", descriptor.as_raw_fd())).unwrap();
    assert_eq!(
        b"[client]\npassword=descriptor-canary\n",
        contents.as_slice()
    );
}

#[test]
fn simplefin_token_maps_locked_and_approval_denied_without_remote_messages() {
    for code in [ErrorCode::Locked, ErrorCode::ApprovalDenied] {
        let fixture = tempfile::tempdir().unwrap();
        let socket = fixture.path().join("broker.sock");
        let server = spawn_server(&socket, move |stream, _request| {
            send_framed_response(
                stream,
                &response(
                    SIMPLEFIN_REQUEST_ID,
                    ResponsePayload::Error(ErrorResponse {
                        code,
                        message: "access_token=remote-secret".to_string(),
                    }),
                ),
                &[],
            );
        });

        let error = Client::new(&socket).request_simplefin_token().unwrap_err();
        server.join().unwrap();

        let expected = match code {
            ErrorCode::Locked => ClientError::Locked,
            ErrorCode::ApprovalDenied => ClientError::ApprovalDenied,
            _ => unreachable!(),
        };
        assert_eq!(expected.to_string(), error.to_string());
        assert!(!error.to_string().contains("remote-secret"));
    }
}

#[test]
fn simplefin_token_rejects_wrong_descriptor_count() {
    let fixture = tempfile::tempdir().unwrap();
    let socket = fixture.path().join("broker.sock");
    let server = spawn_server(&socket, |stream, _request| {
        send_framed_response(
            stream,
            &response(
                SIMPLEFIN_REQUEST_ID,
                ResponsePayload::SimplefinTokenReady { fd_count: 1 },
            ),
            &[],
        );
    });

    let error = Client::new(&socket).request_simplefin_token().unwrap_err();
    server.join().unwrap();

    assert!(matches!(error, ClientError::Protocol));
}

#[test]
fn simplefin_token_rejects_mismatched_response_request_id() {
    let fixture = tempfile::tempdir().unwrap();
    let socket = fixture.path().join("broker.sock");
    let server = spawn_server(&socket, |stream, _request| {
        send_framed_response(
            stream,
            &response(
                "wrong-simplefin-request",
                ResponsePayload::SimplefinTokenReady { fd_count: 0 },
            ),
            &[],
        );
    });

    let error = Client::new(&socket).request_simplefin_token().unwrap_err();
    server.join().unwrap();

    assert!(matches!(error, ClientError::Protocol));
}

#[test]
fn curseforge_token_sends_exact_parameterless_wire_and_receives_one_sealed_descriptor() {
    let fixture = tempfile::tempdir().unwrap();
    let socket = fixture.path().join("broker.sock");
    let server = spawn_server(&socket, |stream, request| {
        assert_eq!(PROTOCOL_VERSION, request.version);
        assert_eq!(CURSEFORGE_REQUEST_ID, request.id);
        let RequestOperation::CurseforgeToken(CurseforgeToken) = request.operation else {
            panic!("expected parameterless CurseForge token request");
        };
        let descriptor = create_config_descriptor(true);
        send_framed_response(
            stream,
            &response(
                CURSEFORGE_REQUEST_ID,
                ResponsePayload::CurseforgeTokenReady { fd_count: 1 },
            ),
            &[descriptor.as_fd()],
        );
    });

    let descriptor = Client::new(&socket)
        .request_curseforge_token()
        .unwrap()
        .into_owned_fd();
    server.join().unwrap();

    let contents = fs::read(format!("/proc/self/fd/{}", descriptor.as_raw_fd())).unwrap();
    assert_eq!(
        b"[client]\npassword=descriptor-canary\n",
        contents.as_slice()
    );
}

#[test]
fn curseforge_token_maps_locked_and_approval_denied_without_remote_messages() {
    for code in [ErrorCode::Locked, ErrorCode::ApprovalDenied] {
        let fixture = tempfile::tempdir().unwrap();
        let socket = fixture.path().join("broker.sock");
        let server = spawn_server(&socket, move |stream, _request| {
            send_framed_response(
                stream,
                &response(
                    CURSEFORGE_REQUEST_ID,
                    ResponsePayload::Error(ErrorResponse {
                        code,
                        message: "api_token=remote-secret".to_string(),
                    }),
                ),
                &[],
            );
        });

        let error = Client::new(&socket).request_curseforge_token().unwrap_err();
        server.join().unwrap();

        let expected = match code {
            ErrorCode::Locked => ClientError::Locked,
            ErrorCode::ApprovalDenied => ClientError::ApprovalDenied,
            _ => unreachable!(),
        };
        assert_eq!(expected.to_string(), error.to_string());
        assert!(!error.to_string().contains("remote-secret"));
        assert!(!error.to_string().contains("api_token"));
    }
}

#[test]
fn curseforge_token_rejects_wrong_descriptor_count() {
    let fixture = tempfile::tempdir().unwrap();
    let socket = fixture.path().join("broker.sock");
    let server = spawn_server(&socket, |stream, _request| {
        send_framed_response(
            stream,
            &response(
                CURSEFORGE_REQUEST_ID,
                ResponsePayload::CurseforgeTokenReady { fd_count: 1 },
            ),
            &[],
        );
    });

    let error = Client::new(&socket).request_curseforge_token().unwrap_err();
    server.join().unwrap();

    assert!(matches!(error, ClientError::Protocol));
}

#[test]
fn curseforge_token_rejects_mismatched_response_request_id() {
    let fixture = tempfile::tempdir().unwrap();
    let socket = fixture.path().join("broker.sock");
    let server = spawn_server(&socket, |stream, _request| {
        send_framed_response(
            stream,
            &response(
                "wrong-curseforge-request",
                ResponsePayload::CurseforgeTokenReady { fd_count: 0 },
            ),
            &[],
        );
    });

    let error = Client::new(&socket).request_curseforge_token().unwrap_err();
    server.join().unwrap();

    assert!(matches!(error, ClientError::Protocol));
}

#[test]
fn curseforge_token_rejects_other_ready_payloads() {
    let fixture = tempfile::tempdir().unwrap();
    let socket = fixture.path().join("broker.sock");
    let server = spawn_server(&socket, |stream, _request| {
        send_framed_response(
            stream,
            &response(
                CURSEFORGE_REQUEST_ID,
                ResponsePayload::SimplefinTokenReady { fd_count: 0 },
            ),
            &[],
        );
    });

    let error = Client::new(&socket).request_curseforge_token().unwrap_err();
    server.join().unwrap();

    assert!(matches!(error, ClientError::Protocol));
}

#[test]
fn rejects_oversized_framed_response() {
    let fixture = tempfile::tempdir().unwrap();
    let socket = fixture.path().join("broker.sock");
    let server = spawn_server(&socket, |mut stream, _request| {
        stream.write_all(&65_537_u32.to_be_bytes()).unwrap();
    });

    let error = Client::new(&socket)
        .request_mysql_config("mysql-gc:prod")
        .unwrap_err();
    server.join().unwrap();

    assert!(matches!(error, ClientError::Protocol));
}
