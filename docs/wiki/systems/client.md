# Secrets Broker Rust client architecture

The crate owns the consumer-side Unix-socket protocol boundary for registered Rust CLIs. The published v0.1.0 API exposes `Client`, `ClientError`, `ScopeChange`, `BrokerErrorCode`, `SealedDescriptor`, and `DescriptorError`.

`Client::default_socket()` uses `/run/secrets-broker/broker.sock`; `Client::new(path)` selects an explicit socket. `unlock(scope)` sends one exact caller-supplied scope and returns the broker's authorized leaf scopes. `request_mysql_config(scope)` sends one exact scope and returns one owned `SealedDescriptor`.

Each operation opens one connection, sends one named MessagePack request, shuts down the write side, and validates one response. Authorization responses are plain MessagePack. Secret-bearing MySQL responses use a four-byte big-endian length prefix and `SCM_RIGHTS` descriptor transfer.

The client caps response payloads at 65,536 bytes. Received descriptors use `MSG_CMSG_CLOEXEC`; the returned value additionally verifies `FD_CLOEXEC` and all required memfd seals before exposing ownership.

The broker remains authoritative for process identity, executable allowlisting, scope registration, grant lifetime, and authd approval. Client errors retain typed broker codes but discard broker-provided message text.

## Integration evidence

Verified: 2026-08-05.

- Broker commit `421612b` includes the compatibility test `tests/mysql_daemon.rs::published_client_unlocks_one_leaf_and_receives_its_sealed_descriptor`, which passes against the published v0.1.0 client.
- The `mysql-gc` migration is committed at `b24acb2`; deployment and live smoke proof are not complete. This client documentation makes no deployment claim.
