# Project Brief: ESP32-P4 Bitcoin Blake2b hardware wallet

## Purpose and owner

Agents build the wallet; the owner directs the work and decides what may be
committed, published, installed, flashed or merged. The control plane helps
agents work from checked sources, small tasks, independent reviews and repeatable
tests. Its Node.js utilities remain reusable by other projects.

The intended product is a **stateless, air-gapped wallet for the Bitcoin
BLAKE2b fork**, written in Rust `no_std`, on the **Waveshare
ESP32-P4-WIFI6-Touch-LCD-3.5**. The intended ESP32-P4 **chip revision is v3.2**;
this is not a confirmed PCB revision or a measurement of the owner's device.
This is the board the owner bought. The owner states that it carries the
installed 5 MP OV5647 camera (recorded 2026-10-26) and believes v3.2 refers to
the chip (2026-11-13). Neither has been checked on the device.

## Start a task

Read [wallet development](docs/runbooks/wallet-development.md), then load only
the sources for the task. `node scripts/wallet-context.js signing` prints the
signing source and check list without running checks or starting agents. `node`
runs the script; `signing` is its topic argument, with no flags. Use `hardware`
for board work or `--help` for all topics.

Keep the outcome, allowed paths, acceptance checks and next role in one short
agreement. The [wallet task worksheet](docs/templates/wallet-task.md) helps an
agent prepare it; it is not extra mandatory paperwork. When the base branch's
review domain requires task records, use the existing validated contracts and
[manual team runbook](docs/runbooks/agent-team.md). Check the live PR before
resuming it; a local note cannot reveal a later halt or changed commit.

## Product constraints

| Requirement | Meaning and source |
| --- | --- |
| Unified-only signing | Refuse legacy sighash requests. The [pinned fork rules](.github/skills/device-references/references/fork-rules.md) define the unified message and test vectors. BLAKE2b proof of work does **not** replace the signing hash with BLAKE2b. |
| First signing scope | [ADR 0004](docs/decisions/0004-first-signing-scope.md), accepted 2026-11-15: the device's own P2WPKH coins only, PSBT version 0, `ALL\|UNIFIED` only, every input or none, one change output it re-derives, fixed size and fee limits. Its refusal table is the test list. Changing a row is an owner decision. |
| Optical transport | The plan is for PSBTs to reach the device through the camera, read by a `no_std` driver written for this project (owner: feasibility report first, 2026-10-26; restated 2026-11-15). The [chip reference](.github/skills/device-references/references/chip-esp32-p4.md#camera-input-what-a-driver-can-build-on) lists what the driver can build on. Nothing is proven on the board. |
| Stateless secrets | Do not persist seeds, private keys or signing history. Secret lifetime, cleanup, placement and recovery need explicit design and tests. |
| Air gap | Firmware must not depend on the onboard C6 or its SDIO link. The owner selected C6 removal or antenna-feed removal; these are different guarantees, neither verified on the device. See the [board reference](.github/skills/device-references/references/board-waveshare-esp32-p4-wifi6-touch-lcd-3.5.md). |
| Evidence before hardware assumptions | Match the actual chip revision, board wiring and selected libraries to the [device references](.github/skills/device-references/SKILL.md). A source capability is not a device test. |
| Bounded hostile input | Transaction, PSBT and optical inputs need explicit size and work limits, checked arithmetic, rejection tests and no runtime panics. Parsing success is not permission to sign. |
| Independent checks | Use Copilot Auto with Intelligence for all roles. Code review, security audit and verification require independent producers in separate sessions. Record observed model and family or mark them unknown under [ADR 0003](docs/decisions/0003-agent-operating-limits.md). |

## Observed repository state — 2026-11-13

Refresh this snapshot before choosing a dependent task.

- `firmware/wallet-core` holds a transaction reader (`tx`) and the fork's
  unified signature hash (`sighash`). It reproduces all 166 vectors of the
  pinned Bitcoin Knots release, holds no key and signs nothing. It has run only
  on a development computer. Its one dependency is `bitcoin_hashes` (SHA-256).
  [PR #36](https://github.com/cuddy-five/esp32p4/pull/36) records its reviews.
- 2026-11-15: no code enforces ADR 0004 yet. The first task under it is the
  PSBT version 0 reader, with the rules that need no key.
- The pinned firmware gate checks formatting, lints, host tests and a RISC-V
  library build. There is no bootable wallet image.
- The `firmware` review domain is `task_required`: a pull request that changes
  `firmware/` and commits no task records fails `task-gate`. Use the
  [wallet task worksheet](docs/templates/wallet-task.md) to prepare them.
- `evidence --base --run`, `gate check`, `task status` and `overview` are
  available. They collect or evaluate facts; they do not start agents. There is
  no automatic dispatcher. The declared rulesets were live with no drift on
  2026-11-13 (`settings check`); check again before relying on them.

## Decisions still needed before dependent implementation

- Choose the Rust crates for secp256k1, BIP32 and BIP39. ADR 0004 leaves them
  open, and its key, ownership and change checks cannot be built without them.
  The PSBT reader that needs no key does not wait for this.
- Choose the QR format for a PSBT too large for one code, with its limits, and
  how the signed PSBT gets back.
- Confirm on the device: chip and PCB revision, the installed camera and its
  wiring, the pin map and the radio rework.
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
