# secrets-broker-client

Typed Rust client for the Osso Secrets Broker, documenting the `v0.4.0` API.

The crate communicates with the local broker over its Unix-domain socket. Secret-bearing MySQL, SimpleFIN, and CurseForge Upload API token operations use sealed file descriptors; browser fill returns only plain metadata and never returns credentials or a credential descriptor.

## API (`v0.4.0`)

- `Client::default_socket()` selects `/run/secrets-broker/broker.sock`; connections open only when an operation runs.
- `Client::new(path)` selects an explicit broker socket.
- `Client::unlock(scope)` requests approval for exactly the supplied scope and returns the broker's authorized leaf scopes in `ScopeChange`.
- `Client::request_mysql_config(scope)` requests exactly the supplied MySQL scope and returns one validated `SealedDescriptor`.
- `Client::request_simplefin_token()` requests the broker's fixed parameterless SimpleFIN token operation and returns one validated `SealedDescriptor`.
- `Client::request_curseforge_token()` requests the broker's fixed parameterless CurseForge Upload API token operation and returns one validated `SealedDescriptor`.
- `Client::request_browser_fill(scope, target_id) -> BrowserFillResult` is the successful browser-fill API; the Rust operation returns `Result<BrowserFillResult, ClientError>` and contains only `BrowserFillResult { filled_count }`.
- `SealedDescriptor::into_owned_fd()` transfers descriptor ownership to the consumer for descriptor-bearing operations only.

A locked browser-fill operation is unlocked and retried by the consumer:

```rust,no_run
use secrets_broker_client::{Client, ClientError};

let client = Client::default_socket();
let scope = "browser:citi";
let target_id = "citi-login";
let result = match client.request_browser_fill(scope, target_id) {
    Err(ClientError::Locked) => {
        client.unlock(scope)?;
        client.request_browser_fill(scope, target_id)?
    }
    result => result?,
};
assert_eq!(result.filled_count, 2);
# Ok::<(), ClientError>(())
```

The consumer owns this `Locked` → unlock the exact registered leaf → one retry flow. The client does not retry automatically or broaden the requested scope. Browser fill has no credential receipt, sealed descriptor, or raw-secret result.

The broker remains authoritative for caller identity, registered consumer executable, registered scope, exact browser origin, and credential selector filling. The client only transports the typed request and validates the plain metadata response. Broker-provided failure messages are discarded: callers receive typed `ClientError` values such as `Locked`, `ApprovalDenied`, `Rejected(BrokerErrorCode)`, `Protocol`, or staged `Transport` errors without remote secret-bearing text.

Responses are size-bounded and validated for protocol version, request identity, payload type, descriptor count, `FD_CLOEXEC`, and required memfd seals where descriptors are used.

## v0.3.0 integration proof

- Source, local tag, and remote tag: `9439cfa62098a6213daa466f69449bc8a99805fc`.
- Local `./run-tests.sh`: 4 unit tests, 15 integration tests, Clippy, and rustfmt passed.
- GitHub CI run `31032638098` passed.
- Broker compatibility commit `c092bf1625bba971a9428da7c974d5e69bf052f1` passed the full runner and exercised a real daemon flow: `Locked` → unlock → exact-origin fill.
- `browser-cli` source and remote revision `34b850125ba037d411f2e4abde330cda3706e6d2` is deployed. Installed SHA-256: `a2bad6e754d3703e15f7a510f6309b1ae6e5b2e05d84d55133d421994361b0d3`.
- Fresh terminal smoke used PID `1478667`, start time `151617732`, and TTY `34816`: initial browser fill returned `Locked`; exact `browser:citi` approval was requested once; one retry returned `filled_count = 2`; no credential output or form submission occurred; the form was cleared afterward; no `browser-cli` process remained.

## License

MIT
