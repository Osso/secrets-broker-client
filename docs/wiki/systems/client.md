# Secrets Broker Rust client architecture

The crate owns the consumer-side Unix-socket protocol boundary for registered Rust CLIs. The v0.3.0 API exposes `Client`, `ClientError`, `ScopeChange`, `BrowserFillResult`, `TransportStage`, `BrokerErrorCode`, `SealedDescriptor`, and `DescriptorError`.

`Client::default_socket()` uses `/run/secrets-broker/broker.sock`; `Client::new(path)` selects an explicit socket. `unlock(scope)` sends one exact caller-supplied scope and returns the broker's authorized leaf scopes. `request_mysql_config(scope)` sends one exact scope. `request_simplefin_token()` sends the fixed parameterless SimpleFIN operation and returns one validated `SealedDescriptor`.

`Client::request_browser_fill(scope, target_id) -> BrowserFillResult` is the successful browser-fill API; the Rust operation returns `Result<BrowserFillResult, ClientError>`. It sends one registered browser scope and target identifier and expects a plain metadata response containing only `filled_count`. It receives no credential, credential receipt, or descriptor. The response is not a secret-bearing descriptor transfer.

For browser fill, the consumer owns the `Locked` → unlock the exact registered leaf → single retry sequence. The client does not retry automatically, select a broader scope, or authorize a different consumer. The broker remains authoritative for caller identity, registered consumer executable, scope registration, exact browser origin, and selector fill.

Each operation opens one connection, sends one named MessagePack request, shuts down the write side, and validates one response. Browser-fill responses are plain MessagePack; secret-bearing MySQL and SimpleFIN responses use a four-byte big-endian length prefix and `SCM_RIGHTS` descriptor transfer.

The client caps response payloads at 65,536 bytes. Received descriptors use `MSG_CMSG_CLOEXEC`; returned descriptors additionally verify `FD_CLOEXEC` and all required memfd seals before exposing ownership. Browser fill performs no descriptor receipt.

Client failures are typed and redacted. Transport failures retain their stage, broker rejection codes remain typed, and broker-provided failure messages are discarded from public errors.

## Current-cycle integration proof

Pending for the v0.3.0 browser-fill API. No broker compatibility, `browser-cli` deployment, live smoke, CI, or release/tag evidence is claimed here until completed.
