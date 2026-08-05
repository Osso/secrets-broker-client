# secrets-broker-client

Typed Rust client for the Osso Secrets Broker, published as `v0.2.0`.

The crate communicates with the local broker over its Unix-domain socket. It never receives credentials in ordinary serialized responses: secret-bearing operations use sealed file descriptors.

## API (`v0.2.0`)

- `Client::default_socket()` selects `/run/secrets-broker/broker.sock`; connections open only when an operation runs.
- `Client::new(path)` selects an explicit broker socket.
- `Client::unlock(scope)` requests approval for exactly the supplied scope and returns the broker's authorized leaf scopes in `ScopeChange`.
- `Client::request_mysql_config(scope)` requests exactly the supplied MySQL scope and returns one validated `SealedDescriptor`.
- `Client::request_simplefin_token()` requests the broker's fixed parameterless SimpleFIN token operation and returns one validated `SealedDescriptor`.
- `SealedDescriptor::into_owned_fd()` transfers descriptor ownership to the consumer.

A locked typed operation can be approved and retried:

```rust,no_run
use secrets_broker_client::{Client, ClientError};

let client = Client::default_socket();
let scope = "mysql-gc:prod";
let config = match client.request_mysql_config(scope) {
    Err(ClientError::Locked) => {
        client.unlock(scope)?;
        client.request_mysql_config(scope)?
    }
    result => result?,
};
let config_fd = config.into_owned_fd();
# Ok::<(), ClientError>(())
```

For SimpleFIN, `request_simplefin_token()` is parameterless and returns one validated `SealedDescriptor`. Consumers unlock the registered fixed leaf `simplefin:access` only when the first request returns `ClientError::Locked`, then retry once. Token parsing and zeroization remain consumer-owned; this crate does not interpret the descriptor contents.

The broker independently verifies the caller process, registered consumer executable, selected or fixed scope, and Pi or terminal-session principal. `unlock` does not authorize an arbitrary executable or scope.

Responses are size-bounded and validated for protocol version, request identity, payload type, descriptor count, `FD_CLOEXEC`, and required memfd seals. Remote broker messages are discarded so they cannot leak secret material through client errors.

## Integration evidence

Verified August 5, 2026.

- Broker compatibility test `tests/mysql_daemon.rs::published_client_unlocks_one_leaf_and_receives_its_sealed_descriptor` passes at broker commit `421612b` against the published v0.1.0 client.
- `mysql-gc` commit `b24acb2` was deployed through `deploy.sh`; installed SHA-256 `292b5aeecc6032b7a2d488a69d10cea8dae947967f23bd54794acdbe292a5325` matched the release artifact.
- Fresh no-Pi PTY proof used terminal principal PID `740060`, start time `148793057`, TTY `34822`: initial grants were empty; the first `mysql_config` returned `Locked`; `mysql-gc` requested exact leaf `mysql-gc:prod`; approval and unlock were recorded; the retry returned `SELECT 1` → `1`; status showed only `mysql-gc:prod`; exact-leaf lock left final grants empty.
- No processes or current runtime configs remained. One unopened mode-0600 artifact dated August 3, 2026, predating deployment, was removed.
- Broker compatibility source `a30c391` passes the targeted SimpleFIN client compatibility test.
- SimpleFIN checkout `df5f8ca` containing source `5731e62` was deployed; installed/release SHA-256 `7ef26f3fb036e7cf417ae1c1f99a42e6fb3b567767340443bcc49e65966ea348` matched.
- Fresh no-Pi PTY proof used terminal principal PID `1173261`, start time `149053622`, TTY `34830`: initial grants were empty; the first `simplefin_token` returned `Locked`; the exact SimpleFIN consumer requested unlock only for `simplefin:access`; approval and unlock were recorded; retry succeeded; `simplefin accounts` succeeded with financial stdout discarded; status showed only `simplefin:access`; exact-leaf lock left final grants empty.
- No SimpleFIN process or token-bearing runtime config/output remained.

## License

MIT
