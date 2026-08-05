# Secrets Broker Rust client

`secrets-broker-client` v0.2.0 provides the typed Rust boundary for registered Secrets Broker consumers. Implementation details are documented in [the client architecture page](../wiki/systems/client.md).

## What it must do

### Authorization

- [x] Request approval for one explicit registered scope through the broker `unlock` operation.
- [x] Return the exact leaf scopes authorized by the broker.
- [x] Preserve broker enforcement of caller identity, executable registration, scope registration, and session principal.

### MySQL descriptor delivery

- [x] Request one explicit MySQL scope without serializing credential contents.
- [x] Accept exactly one descriptor when the broker reports one ready descriptor.
- [x] Require `FD_CLOEXEC` and the `WRITE`, `GROW`, `SHRINK`, and `SEAL` memfd seals.
- [x] Return ownership of the validated descriptor to the consumer.

### SimpleFIN descriptor delivery

- [x] Send the fixed parameterless `simplefin_token` operation without serializing a caller-supplied scope or credential.
- [x] Accept exactly one descriptor when the broker reports one ready SimpleFIN token descriptor.
- [x] Apply the same `FD_CLOEXEC`, memfd seal, descriptor-count, request-identity, and error-redaction checks as MySQL delivery.
- [x] Expose a parameterless `request_simplefin_token()` operation that returns one validated `SealedDescriptor`.
- [x] Return ownership of the validated descriptor; token parsing and zeroization remain consumer responsibilities.

### Failure handling

- [x] Distinguish locked access and denied approval from other broker rejection codes.
- [x] Discard broker-provided error messages from public client errors.
- [x] Reject mismatched protocol versions and request identifiers.
- [x] Reject oversized framed responses and descriptor-count mismatches.
- [x] Fail closed on descriptor-inspection and broker rejection errors.
- [ ] Reject malformed MessagePack responses with a focused test.
- [ ] Fail closed on transport errors with a focused test.

## How it works

- [Client architecture](../wiki/systems/client.md)
- [Secrets Broker contract](../../../secrets-broker/docs/specs/secrets-broker.md)

## Implementation inventory

- `src/client.rs` — typed authorization, MySQL, and SimpleFIN operations plus public errors.
- `src/descriptor.rs` — owned sealed-descriptor validation.
- `src/protocol.rs` — minimal versioned MessagePack wire schema.
- `src/transport.rs` — bounded Unix-socket framing and descriptor receipt.

## Tests asserting this spec

- `src/descriptor.rs` unit tests — CLOEXEC and memfd seal validation.
- `tests/client.rs` — unlock, MySQL, and SimpleFIN wire requests, responses, typed errors, secrecy, framing, and descriptor delivery.

## Current integration evidence

Verified August 5, 2026.

- [x] The canonical broker MySQL compatibility test `tests/mysql_daemon.rs::published_client_unlocks_one_leaf_and_receives_its_sealed_descriptor` passes at broker commit `421612b` against published client v0.1.0.
- [x] Broker compatibility source `a30c391` passes the targeted SimpleFIN client compatibility test against v0.2.0.
- [x] SimpleFIN checkout `df5f8ca` containing source `5731e62` was deployed; installed/release SHA-256 `7ef26f3fb036e7cf417ae1c1f99a42e6fb3b567767340443bcc49e65966ea348` matched.
- [x] A fresh no-Pi PTY terminal principal (PID `1173261`, start time `149053622`, TTY `34830`) proved initial empty grants, `Locked` on the first `simplefin_token`, exact-leaf `simplefin:access` unlock requested by the registered SimpleFIN consumer, recorded approval/unlock, successful retry, `simplefin accounts` success with financial stdout discarded, status containing only `simplefin:access`, exact-leaf lock, and final empty grants.
- [x] No SimpleFIN process or token-bearing runtime config/output remained.
- [x] `mysql-gc` commit `b24acb2` was deployed through `deploy.sh`; installed SHA-256 `292b5aeecc6032b7a2d488a69d10cea8dae947967f23bd54794acdbe292a5325` matched the release artifact.
- [x] A fresh no-Pi PTY terminal principal (PID `740060`, start time `148793057`, TTY `34822`) proved initial empty grants, `Locked` on the first `mysql_config`, exact-leaf `mysql-gc:prod` unlock requested by `mysql-gc`, recorded approval/unlock, retry `SELECT 1` → `1`, status containing only `mysql-gc:prod`, exact-leaf lock, and final empty grants.
- [x] No processes or current runtime configs remained; one unopened mode-0600 artifact dated August 3, 2026, predating deployment, was removed.

## Known gaps (current cycle)

- None for the v0.2.0 authorization and sealed SimpleFIN descriptor integration.

## Out of scope

- Browser fill remains in its current consumer.
- The client does not authorize arbitrary executables, unregistered scopes, or raw secret retrieval.
- Approval policy, human confirmation, token parsing, and token zeroization remain broker/authd or consumer responsibilities.
