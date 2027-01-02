# Can a fresh session recover the same public account?

**Proposed acceptance brief for [#52](https://github.com/cuddy-five/esp32p4/issues/52).**
Before building the recovery screen, prove on a computer that two independent
implementations recover the same account and addresses from published examples.
This draft needs owner agreement before formal planning. It authorizes no key
handling, firmware changes or hardware operations.

## Bound the first check

Start from [main after #61](https://github.com/cuddy-five/esp32p4/tree/788ab86408d179b42dd5e1ef07053c9e3c40a5ee).
The [existing trial](../../experiments/signing-crates/README.md) already tests
selected public examples. Reuse its references and keep the checked values
independent of the Rust implementation. The trial leaves recovery choices
open. [ADR 0004](../decisions/0004-first-signing-scope.md) fixes the account
paths and makes the network a build choice.

Proposed scope for the next task is a host test and an independent Python
checker under `experiments/signing-crates/`. Allow only fixed public example
identifiers. No personal input, device access, external service, signing,
seed generation for users or changes to `firmware/`. Keep all private
intermediates out of logs, files, command arguments and failure messages.
Stop if an independent implementation requires an unapproved dependency.

## Decisions for the owner

- Choose the first recovery input, word list and accepted lengths. Start the
  experiment with the published English examples. Decide separately which
  formats the product accepts and how the user confirms a backup.
- Choose whether users can supply a passphrase, how they explicitly confirm
  an empty one and what input limits and normalization apply. A typo can
  open a different valid account. Decide what trusted comparison the user
  can make after recovery.
- Review libraries for private derivation and cleanup separately from the
  [public account work](https://github.com/cuddy-five/esp32p4/pull/48).
  Defer generating new seeds, optical input and device memory placement.

## Evidence required

| Condition | Expected result | Independent check |
| --- | --- | --- |
| Published English example, then a new process with the same inputs | Both sessions give the same master fingerprint, account public key and first receive address. A fingerprint is a short identifier. Compare the full public key too. | Use the [pinned BIP39 rules](https://github.com/bitcoin/bips/blob/ada341963ab3916e74c98e6de4ba48babc024a75/bip-0039.mediawiki) and the trial's Trezor v0.21 vector 0. Compare the seed in memory only. Derive expected public results independently. |
| Empty passphrase versus the published passphrase, then a one-character change | Each specified case is reproducible. The other account must never be described as proof of a correct backup. | Compare each result with the separate checker. Include equivalent normalized spellings if non-ASCII input is in scope. |
| Unknown word, wrong count, bad checksum or input past the agreed bound | Reject before creating an account. No partial result or echo of the input. | Mutate one condition per case and check the error class and captured output. |
| Published parent and child keys | Derive the correct public keys at each tested step, including a hardened step that requires the parent private key. | Compare against [BIP32 vector 1](https://github.com/bitcoin/bips/blob/ada341963ab3916e74c98e6de4ba48babc024a75/bip-0032.mediawiki). |
| Receive and change on separate network builds | Mainnet uses `m/84'/0'/0'`. Regtest uses `m/84'/1'/0'`. External input cannot switch builds. | Check [BIP84](https://github.com/bitcoin/bips/blob/ada341963ab3916e74c98e6de4ba48babc024a75/bip-0084.mediawiki) receive and change examples. Compute separate regtest expectations. Compare public key material separately from its encoding. |
| Cancel, timeout, failed restore and a second session | No prior account is available. Errors cannot return old results. | Exercise each exit, retry with a different public case and inspect output for leaks. Record which buffers and copies are outside the test's reach. |

Run offline in `devbox` with the locked trial dependencies. A separate
verifier must reproduce the public comparisons and demonstrate that one
incorrect expected address fails the check. Record only case identifiers,
tool versions, exact revision and pass or fail. Require separate code and
security reviews. Device erasure, reset behavior, power loss, memory isolation
and timing still need evidence on the selected board.
