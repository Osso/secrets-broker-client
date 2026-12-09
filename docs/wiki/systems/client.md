# Secrets Broker Rust client architecture

The crate owns the consumer-side Unix-socket protocol boundary for registered Rust CLIs. The v0.3.0 API exposes `Client`, `ClientError`, `ScopeChange`, `BrowserFillResult`, `TransportStage`, `BrokerErrorCode`, `SealedDescriptor`, and `DescriptorError`.

`Client::default_socket()` uses `/run/secrets-broker/broker.sock`; `Client::new(path)` selects an explicit socket. `unlock(scope)` sends one exact caller-supplied scope and returns the broker's authorized leaf scopes. `request_mysql_config(scope)` sends one exact scope. `request_simplefin_token()` sends the fixed parameterless SimpleFIN operation and returns one validated `SealedDescriptor`.

`Client::request_browser_fill(scope, target_id) -> BrowserFillResult` is the successful browser-fill API; the Rust operation returns `Result<BrowserFillResult, ClientError>`. It sends one registered browser scope and target identifier and expects a plain metadata response containing only `filled_count`. It receives no credential, credential receipt, or descriptor. The response is not a secret-bearing descriptor transfer.

The unreleased session-grant management API adds `Client::list_session_grants(root_ref)` returning `Vec<SessionGrant>` (`scope`, `granted_at` in Unix seconds, `label`) and `Client::revoke_session_grant(root_ref, scope)` returning `ScopeChange` with revoked scopes. `scope` is `Option<&str>`; `None` means all. Both use plain version-1 MessagePack and can only succeed when the broker verifies the immediate caller as the Pi server. Existing clients and operations remain unchanged.

For browser fill, the consumer owns the `Locked` → unlock the exact registered leaf → single retry sequence. The client does not retry automatically, select a broader scope, or authorize a different consumer. The broker remains authoritative for caller identity, registered consumer executable, scope registration, exact browser origin, and selector fill.

Each operation opens one connection, sends one named MessagePack request, shuts down the write side, and validates one response. Browser-fill responses are plain MessagePack; secret-bearing MySQL and SimpleFIN responses use a four-byte big-endian length prefix and `SCM_RIGHTS` descriptor transfer.

The client caps response payloads at 65,536 bytes. Received descriptors use `MSG_CMSG_CLOEXEC`; returned descriptors additionally verify `FD_CLOEXEC` and all required memfd seals before exposing ownership. Browser fill performs no descriptor receipt.

Client failures are typed and redacted. Transport failures retain their stage, broker rejection codes remain typed, and broker-provided failure messages are discarded from public errors.

## v0.3.0 integration proof

- Source, local tag, and remote tag: `9439cfa62098a6213daa466f69449bc8a99805fc`.
- Local `./run-tests.sh` passed 4 unit tests, 15 integration tests, Clippy, and rustfmt; GitHub CI run `31032638098` passed.
- Broker compatibility commit `c092bf1625bba971a9428da7c974d5e69bf052f1` passed the full runner and exercised a real daemon `Locked` → unlock → exact-origin fill flow.
- Deployed `browser-cli` source/remote revision: `34b850125ba037d411f2e4abde330cda3706e6d2`; installed SHA-256: `a2bad6e754d3703e15f7a510f6309b1ae6e5b2e05d84d55133d421994361b0d3`.
- Fresh terminal smoke recorded PID `1478667`, start time `151617732`, and TTY `34816`; the first fill was `Locked`, exact `browser:citi` approval happened once, one retry returned `filled_count = 2`, no credential output or submit occurred, the form cleared afterward, and no `browser-cli` process remained.
