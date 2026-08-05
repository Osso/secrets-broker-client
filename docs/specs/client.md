# Secrets Broker Rust client

`secrets-broker-client` provides the typed Rust boundary for registered Secrets Broker consumers. Implementation details are documented in [the client architecture page](../wiki/systems/client.md).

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

### Failure handling

- [x] Distinguish locked access and denied approval from other broker rejection codes.
- [x] Discard broker-provided error messages from public client errors.
- [x] Reject mismatched protocol versions and request identifiers.
- [x] Reject oversized, malformed, or descriptor-count-mismatched responses.
- [x] Fail closed on transport, protocol, descriptor-inspection, or broker rejection errors.

## How it works

- [Client architecture](../wiki/systems/client.md)
- [Secrets Broker contract](https://github.com/Osso/secrets-broker-client)

## Implementation inventory

- `src/client.rs` — typed authorization and MySQL operations plus public errors.
- `src/descriptor.rs` — owned sealed-descriptor validation.
- `src/protocol.rs` — minimal versioned MessagePack wire schema.
- `src/transport.rs` — bounded Unix-socket framing and descriptor receipt.

## Tests asserting this spec

- `src/descriptor.rs` unit tests — CLOEXEC and memfd seal validation.
- `tests/client.rs` — wire requests, responses, typed errors, secrecy, framing, and descriptor delivery.

## Known gaps (current cycle)

- [ ] Prove the released client directly against the canonical broker daemon fixture.
- [ ] Migrate `mysql-gc` and prove locked → approved → single-retry behavior.

## Out of scope

- Browser fill and SimpleFIN typed operations remain in their current consumers.
- The client does not authorize arbitrary executables, unregistered scopes, or raw secret retrieval.
- Approval policy and human confirmation remain broker/authd responsibilities.
