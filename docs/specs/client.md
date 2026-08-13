# Secrets Broker Rust client

`secrets-broker-client` v0.4.0 provides the typed Rust boundary for registered Secrets Broker consumers. Implementation details are documented in [the client architecture page](../wiki/systems/client.md).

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

### CurseForge Upload API token descriptor delivery

- [x] Send the fixed parameterless `curseforge_token` operation without serializing a caller-supplied scope or credential.
- [x] Accept exactly one descriptor when the broker reports one ready CurseForge Upload API token descriptor.
- [x] Apply the same `FD_CLOEXEC`, memfd seal, descriptor-count, request-identity, and error-redaction checks as MySQL delivery.
- [x] Expose a parameterless `request_curseforge_token()` operation that returns one validated `SealedDescriptor`.
- [x] Return ownership of the validated descriptor; token parsing and zeroization remain consumer responsibilities.

### Browser fill

- [x] Expose the literal API `Client::request_browser_fill(scope, target_id) -> BrowserFillResult` through the `Result` return path.
- [x] Return only plain metadata `BrowserFillResult { filled_count }`; never return credentials, a credential receipt, or a sealed descriptor.
- [x] Preserve typed, redacted failures: broker rejection codes remain typed and broker-provided failure text is absent from public client errors.
- [x] Leave authority with the broker for the registered consumer, requested scope, exact browser origin, and selector fill.
- [x] Leave `Locked` → unlock the exact registered leaf → one retry behavior to the consumer; the client must not retry or broaden scope automatically.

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

- `src/client.rs` — typed authorization, MySQL, SimpleFIN, CurseForge Upload API token, and browser-fill operations plus public errors.
- `src/descriptor.rs` — owned sealed-descriptor validation.
- `src/protocol.rs` — minimal versioned MessagePack wire schema.
- `src/transport.rs` — bounded Unix-socket framing and descriptor receipt.

## Tests asserting this spec

- `src/descriptor.rs` unit tests — CLOEXEC and memfd seal validation.
- `tests/client.rs` — unlock, MySQL, SimpleFIN, CurseForge Upload API token, and browser-fill wire requests, responses, typed errors, secrecy, framing, and descriptor delivery.

## v0.3.0 integration proof

- Source, local tag, and remote tag: `9439cfa62098a6213daa466f69449bc8a99805fc`.
- Local `./run-tests.sh` passed 4 unit tests, 15 integration tests, Clippy, and rustfmt; GitHub CI run `31032638098` passed.
- Broker compatibility commit `c092bf1625bba971a9428da7c974d5e69bf052f1` passed the full runner and exercised a real daemon `Locked` → unlock → exact-origin fill flow.
- Deployed `browser-cli` source/remote revision: `34b850125ba037d411f2e4abde330cda3706e6d2`; installed SHA-256: `a2bad6e754d3703e15f7a510f6309b1ae6e5b2e05d84d55133d421994361b0d3`.
- Fresh terminal smoke recorded PID `1478667`, start time `151617732`, and TTY `34816`; the first fill was `Locked`, exact `browser:citi` approval happened once, one retry returned `filled_count = 2`, no credential output or submit occurred, the form cleared afterward, and no `browser-cli` process remained.

## Out of scope

- The client does not authorize arbitrary executables, unregistered scopes, or raw secret retrieval.
- Approval policy, human confirmation, browser-origin discovery, selector policy, and consumer-side retry decisions remain broker/authd or consumer responsibilities.
