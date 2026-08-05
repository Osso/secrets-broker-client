#![forbid(unsafe_code)]
//! Typed Rust client for the Osso Secrets Broker.

mod descriptor;

pub use descriptor::{DescriptorError, SealedDescriptor};
