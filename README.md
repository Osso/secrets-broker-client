# secrets-broker-client

Typed Rust client for the Osso Secrets Broker, published as `v0.1.0`.

The crate communicates with the local broker over its Unix-domain socket. It never receives credentials in ordinary serialized responses: secret-bearing operations use sealed file descriptors.

## API (`v0.1.0`)

- `Client::default_socket()` connects to `/run/secrets-broker/broker.sock`.
- `Client::new(path)` selects an explicit broker socket.
- `Client::unlock(scope)` requests approval for exactly the supplied scope and returns the broker's authorized leaf scopes in `ScopeChange`.
- `Client::request_mysql_config(scope)` requests exactly the supplied scope and returns one validated `SealedDescriptor`.
- `SealedDescriptor::into_owned_fd()` transfers descriptor ownership to the consumer.

A locked scope can be approved and retried:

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

The broker independently verifies the caller process, registered consumer executable, selected scope, and Pi or terminal-session principal. `unlock` does not authorize an arbitrary executable or scope.

Responses are size-bounded and validated for protocol version, request identity, payload type, descriptor count, `FD_CLOEXEC`, and required memfd seals. Remote broker messages are discarded so they cannot leak secret material through client errors.

## Integration evidence

- Broker compatibility test `tests/mysql_daemon.rs::published_client_unlocks_one_leaf_and_receives_its_sealed_descriptor` passes at broker commit `421612b` against the published client.
- The `mysql-gc` migration is committed at `b24acb2`; it is not deployed or live-smoked. No deployment claim is made here.

## License

MIT
