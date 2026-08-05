# secrets-broker-client

Typed Rust client for the [Osso Secrets Broker](https://github.com/Osso).

The crate communicates with the local broker over its Unix-domain socket. It never receives credentials in ordinary serialized responses: secret-bearing operations use sealed file descriptors.

Initial scope: typed scope authorization and sealed MariaDB client configuration delivery.

## License

MIT
