# Secrets Broker Rust client architecture

The crate owns the consumer-side Unix-socket protocol boundary for registered Rust CLIs.

Each operation opens one connection, sends one named MessagePack request, shuts down the write side, and validates one response. Authorization responses are plain MessagePack. Secret-bearing MySQL responses use a four-byte big-endian length prefix and `SCM_RIGHTS` descriptor transfer.

The client caps response payloads at 65,536 bytes. Received descriptors use `MSG_CMSG_CLOEXEC`; the returned value additionally verifies `FD_CLOEXEC` and all required memfd seals before exposing ownership.

The broker remains authoritative for process identity, executable allowlisting, scope registration, grant lifetime, and authd approval. Client errors retain typed broker codes but discard broker-provided message text.
