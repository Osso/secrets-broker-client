#![forbid(unsafe_code)]
//! Typed Rust client for the Osso Secrets Broker.

mod client;
mod descriptor;
mod protocol;
mod transport;

pub use client::{
    BrowserFillResult, Client, ClientError, DEFAULT_SOCKET_PATH, ScopeChange, TransportStage,
};
pub use descriptor::{DescriptorError, SealedDescriptor};
pub use protocol::{BrokerErrorCode, PROTOCOL_VERSION, SessionGrant};
