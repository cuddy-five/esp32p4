# Project Brief: ESP32-P4 Bitcoin Blake2b hardware wallet

## Purpose and owner

Agents build the wallet; the owner directs the work and decides what may be
committed, published, installed, flashed or merged. The control plane helps
agents work from checked sources, small tasks, independent reviews and repeatable
tests. Its Node.js utilities remain reusable by other projects.

The intended product is a **stateless, air-gapped wallet for the Bitcoin
BLAKE2b fork**, written in Rust `no_std`, on the **Waveshare
ESP32-P4-WIFI6-Touch-LCD-3.5**. The [unit readout](.github/skills/device-references/references/board-waveshare-esp32-p4-wifi6-touch-lcd-3.5.md)
reports ESP32-P4 **chip revision v3.2**, 40 MHz crystal and 16 MB flash.
Confirm the PCB revision separately. The owner reports an installed 5 MP
OV5647 sensor. Its identity and wiring still need device checks.

## Start a task

Read [wallet development](docs/runbooks/wallet-development.md), then load only
the sources for the task. `node scripts/wallet-context.js signing` prints the
signing source and check list without running checks or starting agents. `node`
runs the script; `signing` is its topic argument, with no flags. Use `hardware`
for board work or `--help` for all topics.

Keep the outcome, allowed paths, acceptance checks and next role in one short
agreement. The [wallet task worksheet](docs/templates/wallet-task.md) helps an
agent prepare it; it is not extra mandatory paperwork. When the base branch's
review domain requires firmware task records, first agree on the short
[acceptance brief](docs/templates/wallet-task.md#when-task-records-are-required),
then use the existing validated contracts and [manual team runbook](docs/runbooks/agent-team.md).
Check the live PR before resuming it; a local note cannot reveal a later halt
or changed commit.

## Product constraints

| Requirement | Meaning and source |
| --- | --- |
| Unified-only signing | Refuse legacy sighash requests. The [pinned fork rules](.github/skills/device-references/references/fork-rules.md) define the unified message and test vectors. BLAKE2b proof of work does **not** replace the signing hash with BLAKE2b. |
| First signing scope | [ADR 0004](docs/decisions/0004-first-signing-scope.md), accepted 2026-11-15: the device's own P2WPKH coins only, PSBT version 0, `ALL\|UNIFIED` only, every input or none, one change output it re-derives, fixed size and fee limits. Its refusal table is the test list. Changing a row is an owner decision. |
| Optical transport | The plan is for PSBTs to reach the device through the camera, read by a `no_std` driver written for this project (owner: feasibility report first, 2026-10-26; restated 2026-11-15). The [chip reference](.github/skills/device-references/references/chip-esp32-p4.md#camera-input-what-a-driver-can-build-on) lists what the driver can build on. Prioritize quick first reads across the whole frame. Keep full detail and avoid lossy compression, downsampling and forced centering. [Measure scan reliability](docs/runbooks/camera-feasibility.md#evidence-for-an-authorized-board-trial) on the board. |
| Stateless secrets | Do not persist seeds, private keys or signing history. Secret lifetime, cleanup, placement and recovery need explicit design and tests. |
| Air gap | Leave the C6 attached for public tests. Treat it as active. Wallet firmware must work without the C6 and must never initialize or use its SDIO link, Wi-Fi or BLE. The owner will choose how to isolate the radio after the prototype. [Verify isolation](docs/runbooks/camera-feasibility.md) before any real secrets or funds. |
| Evidence before hardware assumptions | Match the actual chip revision, board wiring and selected libraries to the [device references](.github/skills/device-references/SKILL.md). A source capability is not a device test. |
| Bounded hostile input | Transaction, PSBT and optical inputs need explicit size and work limits, checked arithmetic, rejection tests and no runtime panics. Parsing success is not permission to sign. |
| Independent checks | The owner selects Astra or Copilot. Copilot uses Auto with Intelligence. Code review, security audit and verification require independent producers in separate sessions. Record observed model and family or mark them unknown under [ADR 0003](docs/decisions/0003-agent-operating-limits.md). |

## Observed repository state — 2027-01-01

At [main after #61](https://github.com/cuddy-five/esp32p4/tree/788ab86408d179b42dd5e1ef07053c9e3c40a5ee)
the [wallet library](firmware/wallet-core/src/lib.rs) reads transactions and
PSBT v0, checks policy and origins, matches claims against a separately
trusted BIP84 public account and reproduces 166 unified digest vectors.
[Milestone 1](https://github.com/cuddy-five/esp32p4/issues/50) links the
independent reviews. No seed recovery, private derivation or signing path
is implemented. Public account matching proves neither private-key possession
nor whether a coin is unspent.

- The firmware gate checks formatting, lints, host tests and a RISC-V build.
  [#58](https://github.com/cuddy-five/esp32p4/pull/58) added the build-only
  [p4-link](firmware/p4-link) executable and linker map.
  [#61](https://github.com/cuddy-five/esp32p4/pull/61) moved that check to
  esp-hal 1.3.0 and Rust 1.100.1. This is a high-performance core build/link
  check only; nothing has executed on the physical board. Before a board
  trial, identify the PCB and check the [startup advisory](.github/skills/device-references/references/chip-esp32-p4.md#before-the-first-boot).
- The `firmware` review domain is `task_required`: a pull request that changes
  `firmware/` and commits no task records fails `task-gate`. Use the
  [wallet task worksheet](docs/templates/wallet-task.md) to prepare them.
- `evidence --base --run`, `gate check`, `task status` and `overview` are
  available. They collect or evaluate facts; they do not start agents. There is
  no automatic dispatcher. Run `settings check` before relying on live rules.

## Decisions still needed before dependent implementation

- Review BIP39, private derivation and signing separately. [PR #48](https://github.com/cuddy-five/esp32p4/pull/48)
  selected `bip32` and `k256` for public derivation only.
- Choose the QR format for a PSBT too large for one code, with its limits, and
  how the signed PSBT gets back.
- Confirm the PCB revision, camera identity, wiring and pin map. Measure
  the selected radio isolation separately after the prototype.
- Choose the transaction review UI and what the user must approve on screen.
- Resolve RDTS applicability from pinned rules; choose entropy conditioning,
  secret-memory placement and cleanup evidence. Camera noise is not assumed safe.
- Select and prove the HAL/driver/boot path for the actual silicon. esp-hal
  supports this chip from revision v3.0 (see the
  [chip reference](.github/skills/device-references/references/chip-esp32-p4.md));
  nothing has run on the board. Secure boot, eFuses, flashing and physical
  rework require a separate owner-reviewed plan.

See [issue #21](https://github.com/cuddy-five/esp32p4/issues/21) for the existing
firmware decisions. Do not fill these gaps from model memory or historical
research. Work on independent, unblocked tasks while a decision is pending.

## Acceptance and limits

Each slice needs a reproducible result, source-backed expected behavior, negative
tests where relevant, an independent review, and a verifier's actual commands
and outcomes tied to the same snapshot. The wallet guide maps these to build
stages. A green host test or cross-build does not establish device operation,
radio isolation, secret erasure or readiness to hold funds.

Before trusting a different or smaller model with wallet work, repeat the
per-agent [live check](docs/runbooks/agent-tools.md#live-check-record) on one
bounded task. Passing documentation checks does not prove that a model performs
well. Paid runs remain owner-directed.
