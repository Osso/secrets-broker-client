use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const PROTOCOL_VERSION: u16 = 1;
pub(crate) const UNLOCK_REQUEST_ID: &str = "secrets-broker-client-unlock";
pub(crate) const MYSQL_CONFIG_REQUEST_ID: &str = "secrets-broker-client-mysql-config";
pub(crate) const SIMPLEFIN_TOKEN_REQUEST_ID: &str = "secrets-broker-client-simplefin-token";
pub(crate) const LIST_SESSION_GRANTS_REQUEST_ID: &str = "secrets-broker-client-list-session-grants";
pub(crate) const REVOKE_SESSION_GRANT_REQUEST_ID: &str =
    "secrets-broker-client-revoke-session-grant";
pub(crate) const BROWSER_FILL_REQUEST_ID: &str = "secrets-broker-client-browser-fill";

#[derive(Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ProtocolRequest<'a> {
    version: u16,
    request_id: &'a str,
    operation: RequestOperation<'a>,
}

impl<'a> ProtocolRequest<'a> {
    pub(crate) fn unlock(scope: &'a str) -> Self {
        Self {
            version: PROTOCOL_VERSION,
            request_id: UNLOCK_REQUEST_ID,
            operation: RequestOperation::Unlock(ScopeRequest { scope }),
        }
    }

    pub(crate) fn mysql_config(scope: &'a str) -> Self {
        Self {
            version: PROTOCOL_VERSION,
            request_id: MYSQL_CONFIG_REQUEST_ID,
            operation: RequestOperation::MysqlConfig(MysqlConfig { scope }),
        }
    }

    pub(crate) fn simplefin_token() -> Self {
        Self {
            version: PROTOCOL_VERSION,
            request_id: SIMPLEFIN_TOKEN_REQUEST_ID,
            operation: RequestOperation::SimplefinToken(SimplefinToken),
        }
    }

    pub(crate) fn list_session_grants(root_ref: &'a str) -> Self {
        Self {
            version: PROTOCOL_VERSION,
            request_id: LIST_SESSION_GRANTS_REQUEST_ID,
            operation: RequestOperation::ListSessionGrants(ListSessionGrants { root_ref }),
        }
    }

    pub(crate) fn revoke_session_grant(root_ref: &'a str, scope: Option<&'a str>) -> Self {
        Self {
            version: PROTOCOL_VERSION,
            request_id: REVOKE_SESSION_GRANT_REQUEST_ID,
            operation: RequestOperation::RevokeSessionGrant(RevokeSessionGrant { root_ref, scope }),
        }
    }

    pub(crate) fn browser_fill(scope: &'a str, target_id: &'a str) -> Self {
        Self {
            version: PROTOCOL_VERSION,
            request_id: BROWSER_FILL_REQUEST_ID,
            operation: RequestOperation::BrowserFill(BrowserFill { scope, target_id }),
        }
    }
}

#[derive(Serialize)]
#[serde(tag = "type", content = "parameters", rename_all = "snake_case")]
enum RequestOperation<'a> {
    Unlock(ScopeRequest<'a>),
    MysqlConfig(MysqlConfig<'a>),
    SimplefinToken(SimplefinToken),
    BrowserFill(BrowserFill<'a>),
    ListSessionGrants(ListSessionGrants<'a>),
    RevokeSessionGrant(RevokeSessionGrant<'a>),
}

#[derive(Serialize)]
#[serde(deny_unknown_fields)]
struct ScopeRequest<'a> {
    scope: &'a str,
}

#[derive(Serialize)]
#[serde(deny_unknown_fields)]
struct MysqlConfig<'a> {
    scope: &'a str,
}

#[derive(Serialize)]
#[serde(deny_unknown_fields)]
struct SimplefinToken;

#[derive(Serialize)]
#[serde(deny_unknown_fields)]
struct BrowserFill<'a> {
    scope: &'a str,
    target_id: &'a str,
}

#[derive(Serialize)]
#[serde(deny_unknown_fields)]
struct ListSessionGrants<'a> {
    root_ref: &'a str,
}

#[derive(Serialize)]
#[serde(deny_unknown_fields)]
struct RevokeSessionGrant<'a> {
    root_ref: &'a str,
    scope: Option<&'a str>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SessionGrant {
    pub scope: String,
    pub granted_at: u64,
    pub label: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ProtocolResponse {
    pub(crate) version: u16,
    pub(crate) request_id: String,
    pub(crate) payload: ResponsePayload,
}

#[derive(Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub(crate) enum ResponsePayload {
    Unlocked { scopes: Vec<String> },
    MysqlConfigReady { fd_count: usize },
    SimplefinTokenReady { fd_count: usize },
    BrowserFilled { filled_count: usize },
    SessionGrants { grants: Vec<SessionGrant> },
    SessionGrantRevoked { scopes: Vec<String> },
    Error(ErrorResponse),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ErrorResponse {
    pub(crate) code: BrokerErrorCode,
    #[serde(rename = "message")]
    _message: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Error, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum BrokerErrorCode {
    #[error("approval was denied")]
    ApprovalDenied,
    #[error("request was invalid")]
    InvalidRequest,
    #[error("scope is locked")]
    Locked,
    #[error("caller identity was rejected")]
    ProcessIdentity,
    #[error("scope was not found")]
    ScopeNotFound,
    #[error("target did not match the approved scope")]
    TargetMismatch,
    #[error("consumer was not authorized")]
    UnauthorizedConsumer,
    #[error("operation was unavailable")]
    Unavailable,
}
