# Secrets Broker Rust client architecture

The crate owns the consumer-side Unix-socket protocol boundary for registered Rust CLIs. The published v0.2.0 API exposes `Client`, `ClientError`, `ScopeChange`, `BrokerErrorCode`, `SealedDescriptor`, and `DescriptorError`.

`Client::default_socket()` uses `/run/secrets-broker/broker.sock`; `Client::new(path)` selects an explicit socket. `unlock(scope)` sends one exact caller-supplied scope and returns the broker's authorized leaf scopes. `request_mysql_config(scope)` sends one exact scope. `request_simplefin_token()` sends the fixed parameterless SimpleFIN operation and returns one validated `SealedDescriptor`. Consumers unlock fixed leaf `simplefin:access` only after a `Locked` response; token parsing and zeroization remain consumer-owned.

Each operation opens one connection, sends one named MessagePack request, shuts down the write side, and validates one response. Authorization responses are plain MessagePack. Secret-bearing MySQL and SimpleFIN responses use a four-byte big-endian length prefix and `SCM_RIGHTS` descriptor transfer.

The client caps response payloads at 65,536 bytes. Received descriptors use `MSG_CMSG_CLOEXEC`; the returned value additionally verifies `FD_CLOEXEC` and all required memfd seals before exposing ownership.

The broker remains authoritative for process identity, executable allowlisting, scope registration, grant lifetime, and authd approval. Client errors retain typed broker codes but discard broker-provided message text. Consumers remain responsible for interpreting descriptor contents and zeroizing domain secrets.

## Integration evidence

Verified: August 5, 2026.

- Broker commit `421612b` includes the MySQL compatibility test `tests/mysql_daemon.rs::published_client_unlocks_one_leaf_and_receives_its_sealed_descriptor`, which passes against published client v0.1.0.
- `mysql-gc` commit `b24acb2` was deployed through `deploy.sh`; installed SHA-256 `292b5aeecc6032b7a2d488a69d10cea8dae947967f23bd54794acdbe292a5325` matched the release artifact.
- In a fresh no-Pi PTY, terminal principal PID `740060` / start time `148793057` / TTY `34822` began with empty grants. The first MySQL request returned `Locked`; `mysql-gc` then requested exact leaf `mysql-gc:prod`, authd approval/unlock were recorded, and the single retry returned `SELECT 1` → `1`. Status showed only grant origin/scope `mysql-gc:prod`; exact-leaf lock produced final empty grants.
- No processes or current runtime configs remained. One unopened mode-0600 artifact dated August 3, 2026, predating deployment, was removed.
- Broker compatibility source `a30c391` passes the targeted SimpleFIN client compatibility test.
- SimpleFIN checkout `df5f8ca` containing source `5731e62` was deployed; installed/release SHA-256 `7ef26f3fb036e7cf417ae1c1f99a42e6fb3b567767340443bcc49e65966ea348` matched.
- In a fresh no-Pi PTY, terminal principal PID `1173261` / start time `149053622` / TTY `34830` began with empty grants. The first SimpleFIN token request returned `Locked`; the exact SimpleFIN consumer requested unlock only for `simplefin:access`, approval/unlock were recorded, and the retry succeeded. `simplefin accounts` succeeded with financial stdout discarded. Status showed only grant origin/scope `simplefin:access`; exact-leaf lock produced final empty grants.
- No SimpleFIN process or token-bearing runtime config/output remained.
