# ESP32-P4 wallet roadmap

**First goal** — Recover a wallet for one session, review one payment on the
device and return the transaction file with partial signatures to Bitcoin
Knots for finalization. Prove the complete flow on a local test network
before considering real funds. The computer that prepares the transaction
may be malicious.

[Live roadmap and milestones](https://github.com/cuddy-five/esp32p4/issues/49) ·
[Current board work](https://github.com/cuddy-five/esp32p4/issues/51) ·
[Open hardware and fork decisions](https://github.com/cuddy-five/esp32p4/issues/21)

This file records the order, dependencies and evidence for the wallet.
GitHub issues track progress. The [project brief](PROJECT.md) and
[accepted decisions](docs/decisions/0004-first-signing-scope.md) govern scope.
The [agent team roadmap](docs/architecture/section-one-roadmap-draft.md)
covers the tools that support the work.

## Starting point

At [main after #61](https://github.com/cuddy-five/esp32p4/tree/788ab86408d179b42dd5e1ef07053c9e3c40a5ee)
the project has a tested Rust library, a separate experiment and a build-only
high-performance core link check. Nothing has executed on the physical board.
**There is no release approved for holding funds.**

| What is merged | What it proves | What remains open |
| --- | --- | --- |
| [Transaction reader and unified digest #36](https://github.com/cuddy-five/esp32p4/pull/36) | The digest matches 166 pinned examples. | A digest still needs a signing policy, user approval and a signature. |
| [PSBT v0 reader and checks #42](https://github.com/cuddy-five/esp32p4/pull/42) | Checks transaction file structure, amounts, fees, script types and permitted hash declarations. | The computer can lie about keys and spent outputs. |
| [Origin inspector and isolated trial #46](https://github.com/cuddy-five/esp32p4/pull/46) | Checks a claimed public key and path against a script. The [trial](experiments/signing-crates/README.md) uses public examples. | A malicious host can invent a consistent claim. The trial is a link probe and must never be flashed. |
| [Ownership test brief #47](docs/runbooks/bip84-ownership-tests.md) and [account matching #48](https://github.com/cuddy-five/esp32p4/pull/48) | Checks all inputs and claimed outputs against a separately trusted BIP84 account. | A trusted local account source, private derivation and signing are still pending. |
| [p4-link #58](https://github.com/cuddy-five/esp32p4/pull/58) and [esp-hal 1.3.0 #61](https://github.com/cuddy-five/esp32p4/pull/61); [link task records](.github/control-plane/records/task_p4-hp-link/) and [upgrade task records](.github/control-plane/records/task_esp-hal-1-3/) | Builds and links a high-performance core executable using esp-hal 1.3.0 and Rust 1.100.1 as preparation for [board work #51](https://github.com/cuddy-five/esp32p4/issues/51). | Build/link only; no boot, peripheral or physical board behavior has been demonstrated. |

**Current focus** — [Board and camera feasibility](docs/runbooks/camera-feasibility.md).
The C6 may stay attached for public development. Assume it can transmit.
The owner will select the isolation process after the prototype. Verify it
before handling real secrets or funds.

## What the first signer may do

The target is a stateless, air-gapped Waveshare ESP32-P4 wallet for the
**Bitcoin BLAKE2b fork**. Check the [pinned Bitcoin Knots rules](.github/skills/device-references/references/fork-rules.md)
for this chain. A ticker or a feature available on another Bitcoin network
cannot establish compatibility. BLAKE2b is used for proof of work. The
unified signing digest uses tagged SHA-256.

[ADR 0004](docs/decisions/0004-first-signing-scope.md) fixes the first scope.

- Accept a partially signed Bitcoin transaction (PSBT) version 0. Spend only
  the wallet's own native single-key SegWit outputs (P2WPKH). Sign every
  input or none, using `ALL | UNIFIED` (`0x21`) only.
- Use mainnet `m/84'/0'/0'/c/i` with branch 0 for receiving, 1 for change
  and an index below 100,000. Use a separate regtest build with coin type
  `1'`. The host cannot select the network.
- Enforce the 65,536-byte, 16-input, 16-output, amount and fee limits.
  Check the [five allowed destination types](docs/decisions/0004-first-signing-scope.md#scope).
  Paying a Taproot address does not grant permission to spend Taproot inputs.
- Keep all outputs visible during public matching. In the finished wallet,
  show verified change separately from payments only after local derivation.
  Refuse a failed change claim or a second change output.

**Where trust starts.** A stateless wallet can reconstruct its account each
session from recovery material provided directly to the device. The intended
design keeps secrets and signing history out of persistent storage. In early
tests, a known public account stands in for that local source. Never let the
computer supply both the reference account and the transaction. Matching a
four-byte fingerprint alone is insufficient. Even an exact key match cannot
prove that a coin is still unspent.

## Six milestones

Work on one bounded implementation task at a time. Hardware research can
start alongside public-vector work. Use the linked issues for the detailed
test lists and unresolved decisions.

### 1. [Check the whole transaction against a trusted account](https://github.com/cuddy-five/esp32p4/issues/50)

Derive the expected public key for each claimed path. Compare the whole key
and script. Test a forged fingerprint, a matching script for the wrong key,
an invalid curve point, a foreign input in the last position and a second
change claim. One failure must reject the entire result. Prove the input,
memory and work bounds. This stage accepts no seed and produces no signature.

### 2. [Prove board identity, isolation and camera feasibility](https://github.com/cuddy-five/esp32p4/issues/51)

Use the [board record](.github/skills/device-references/references/board-waveshare-esp32-p4-wifi6-touch-lcd-3.5.md)
and [chip reference](.github/skills/device-references/references/chip-esp32-p4.md).
Confirm the actual board, chip, wiring and sensor. Report camera feasibility
before driver work. Demonstrate boot, sensor identification and bounded
capture separately. Record the radio isolation achieved on the unit.
Disconnecting an antenna leaves the C6 running. Demonstrate that the wallet
operates without the ESP32-C6 radio module or its SDIO data link. Check
whether other processors and peripheral transfers can reach sensitive memory.

### 3. [Recover the same wallet and clear the session](https://github.com/cuddy-five/esp32p4/issues/52)

Decide how the user enters a backup, whether passphrases are supported and
whether to offer seed generation. Start with public BIP39, BIP32 and BIP84
vectors. Prove that a fresh recovery recreates the expected account and
receive address. Connect that local account to milestone 1. Use milestone 2
hardware evidence to check memory placement, timing assumptions, cleanup on
error, cancellation, timeout, reset and power loss. Check logs and crash
dumps for accidental retention. The owner must review any proposed source of
randomness and what happens when it fails.

### 4. [Prove one payment with Knots on regtest](https://github.com/cuddy-five/esp32p4/issues/53)

After milestone 1 and the public recovery vectors from milestone 3, exercise
the approved signing rules with public test data. Bind approval to the exact
reviewed transaction and spent outputs. Return no signed result on mutation,
cancellation or failure. Independently verify each deterministic low-S ECDSA
signature and preservation of unknown PSBT fields. Have the pinned node
create, finalize and accept the transaction with fork activation configured.
Record node version, test settings and results. Resolve applicable temporary
transaction restrictions (RDTS) with the owner in [#21](https://github.com/cuddy-five/esp32p4/issues/21).

### 5. [Review and exchange a payment on the device](https://github.com/cuddy-five/esp32p4/issues/54)

Combine milestones 1–4. Select a bounded QR format for the camera and decide
how to return the PSBT without breaking the air gap. Measure first-read
speed and exact recovery without repositioning on phones and paper. Scan
the [full camera frame](docs/runbooks/camera-feasibility.md#how-to-keep-scans-quick)
without lossy compression or a fixed center crop.
Reject mixed sessions and conflicting frames. Handle missing, repeated,
out-of-order and oversized data safely. Verify receive addresses locally.
Explain the privacy impact before exporting account public data. Display
the network, destinations, amounts, fee and verified change on the device.
Require explicit confirmation. Test cancellation and substitution between
display and signing. Repeat the complete camera-to-screen flow on regtest.

### 6. [Verify a release and prepare for updates](https://github.com/cuddy-five/esp32p4/issues/55)

Repeat the earlier checks on the exact release candidate. Reproduce the
binary independently, compare hashes and record source, tools, dependencies
and board identity. Test update authentication, rollback policy, interrupted
updates and recovery. Bring unresolved findings to the owner. Secure boot,
eFuses, flashing and physical rework each need a separately authorized plan.
Only the owner decides whether a particular build may be released.

## Decisions beyond the first signer

These are candidates. The owner can defer or decline each one. For a new
spending type, first pin the fork release, check consensus and relay rules,
verify the host can create and finalize the intended PSBT, and document
what the device must display or refuse. Record any changed signing scope in
an owner-reviewed decision before implementing it.

| Candidate | What would justify proceeding |
| --- | --- |
| BIP39 passphrases and additional recovery methods | Show interoperable restore, normalization and confirmation. A wrong passphrase can open a different valid wallet. |
| Hardware-generated entropy and optional dice input | Specify the source, conditioning, health checks, failure behavior and independent review. Do not assume camera noise is suitable. |
| Animated QR and larger transfers | Compare wallet interoperability, memory bounds, timeouts, mixed-session rejection and privacy. Keep transaction limits independent of transport. |
| Taproot spending and Schnorr signatures | Confirm fork-specific unified digest coverage and independent vectors. Start with a precise spend path and refusal rules. |
| Descriptors and multisignature | Authenticate the policy and cosigners on every stateless restore. Test substitution, recovery and change verification. |
| Timelocks and Miniscript | Explain every spending condition on screen. Test each branch, delay and recovery condition against node behavior. |
| Anti-exfiltration signing protocols | Confirm compatible host support and define the extra optical exchanges, abort behavior and privacy tests. Require specialist review. |
| PSBT v2 or additional wallet protocols | Require explicit support from the selected node and wallet software, independent fixtures and a reviewed format decision. |

Watch for changes to the pinned fork and its activation rules. Reopen the
affected evidence when the node version, board, compiler, dependency or
threat model changes. A previous release decision applies only to its build.

## How to keep the roadmap current

1. **Start from the [live tracker](https://github.com/cuddy-five/esp32p4/issues/49).**
   Check the latest main branch, linked PR, owner decisions and any halt.
   Choose one small outcome using the [wallet worksheet](docs/templates/wallet-task.md).
2. **Agree on the assignment.** The owner chooses when to switch between
   Astra and Copilot. A useful split is security-sensitive implementation
   for Astra and focused documentation, fixtures or test mapping for Copilot.
   Keep the producer, reviewers and verifier independent under
   [ADR 0003](docs/decisions/0003-agent-operating-limits.md).
3. **Use the [control plane](docs/runbooks/agent-team.md).** Firmware PRs
   require task records. For high-risk work verify the actual plan approval
   before coding. A status summary or checklist cannot grant permission.
   Run the [wallet checks](docs/runbooks/wallet-development.md#run-the-existing-checks),
   record independent results for the same code revision and leave the
   final merge decision to the owner.
4. **Maintain the evidence.** Link the merged PR, commit, checks and remaining
   limitations from the relevant issue. Update the tracker when status changes.
   Update this file in a reviewed PR when scope, dependencies or completion
   criteria change. Keep private material out of issues, tests and records.
