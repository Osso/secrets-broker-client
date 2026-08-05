# secrets-broker-client

Typed Rust client for the Osso Secrets Broker.

The crate communicates with the local broker over its Unix-domain socket. It never receives credentials in ordinary serialized responses: secret-bearing operations use sealed file descriptors.

## API

The initial API supports exact-scope authorization and sealed MariaDB client configuration delivery:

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

The broker still independently verifies the caller process, registered consumer executable, selected scope, and Pi or terminal-session principal. `unlock` cannot authorize an arbitrary executable or scope.

Responses are size-bounded and validated for protocol version, request identity, payload type, descriptor count, `FD_CLOEXEC`, and required memfd seals. Remote broker messages are discarded so they cannot leak secret material through client errors.

## License

MIT
