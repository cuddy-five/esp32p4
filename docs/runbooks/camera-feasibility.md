# Camera feasibility with the radio attached

**Recommendation for [milestone 2](https://github.com/cuddy-five/esp32p4/issues/51).**
**Scan the whole 800 × 640 RAW8 frame at its original sampling.** Let
people hold a visible code anywhere in the field of view. Keep the quiet
zone around it. Avoid JPEG, downsampling and a mandatory center crop in the
decode path. Draw the UI in strips. A smaller display preview may guide
framing but must never be the decoder input. The first board trial should
prove one complete capture before attempting a stream. This host design
includes no firmware, driver or authorization to flash.

## Development boundary

The owner is leaving the ESP32-C6 connected through prototype development.
Treat the radio as capable of transmitting from power-on. The
[board schematic review](../../.github/skills/device-references/references/board-waveshare-esp32-p4-wifi6-touch-lcd-3.5.md#facts)
shows a shared supply and an enable pull-up. Omitting networking in the P4
application cannot prove radio silence.

- Use public fixtures, synthetic markers and test coins only. Keep personal
  addresses, real wallet files, seeds and camera images of secrets off the
  prototype. Keep images out of logs, flash, dumps and network services.
- Do not initialize Wi-Fi, Bluetooth, the hosted network stack or the C6
  SDIO connection. The wallet must function with no response from the C6.
  Check the linked components, startup path and observed bus activity.
- After the prototype, the owner chooses the physical isolation method.
  Disconnecting an antenna leaves an active processor. Verify the chosen
  guarantee through power-on, reset, boot, use and shutdown, then repeat
  the wallet tests in the final configuration. Leave [#21](https://github.com/cuddy-five/esp32p4/issues/21)
  and the isolation part of #51 open until measured. No claim of an air gap
  or use of real secrets before independent isolation and cleanup evidence.
  Release and real funds also require the owner's separate decision.

## Why use external buffers

The [pinned OV5647 setup](https://github.com/espressif/esp-video-components/blob/48c1892af113407f118b588a1d2999ab0474bad8/esp_cam_sensor/sensors/ov5647/ov5647.c#L127-L145)
describes 800 × 640 RAW8 over two lanes. Confirm the module, clock,
orientation and actual row pitch. The board advertises 32 MiB PSRAM.
The P4 has [768 KiB of L2 memory](../../.github/skills/device-references/references/chip-esp32-p4.md#memory-access-and-power)
before code, stacks and other users. At one byte per pixel, excluding padding:

| Option | Bytes | Decision |
| --- | ---: | --- |
| One internal frame | 512,000 | Leaves at most 274,432 internal bytes. Do not assume they are free. |
| Two internal frames | 1,024,000 | Exceeds the entire L2 region by 237,568 bytes. |
| One external frame | 512,000 | Consider only after demonstrating safe stop without an immediate replacement buffer. |
| External frame plus spare | 1,024,000 | First choice if the board passes DMA and cache tests. Count driver-owned memory in this total. |
| Borrowed RAW8 rows | 0 additional pixel bytes | Expose every active sample. Never read the padding as image data. |
| Optional 800 × 640 luminance plane | 512,000 | Reserve in PSRAM only if the decoder requires contiguous grayscale input. |
| One 320 × 16 RGB565 display strip | 10,240 | Avoid a 307,200-byte full-screen framebuffer. |

The [reference CSI receiver](https://github.com/espressif/esp-idf/blob/0e6b480f858c69862ffb6001d96e9eef74599a6e/components/esp_driver_cam/csi/src/esp_cam_ctlr_csi.c#L191-L203)
can allocate its own full backup frame in PSRAM. Its
[completion path](https://github.com/espressif/esp-idf/blob/0e6b480f858c69862ffb6001d96e9eef74599a6e/components/esp_driver_cam/csi/src/esp_cam_ctlr_csi.c#L395-L441)
arms the next transfer before the completion callback. With backup
disabled and no valid next buffer it can assert. Account for a driver
backup **or** provide a safe replacement strategy. Do not accidentally
reserve a third frame. Two slots alone cannot protect a slow reader.
The C code informs a future Rust implementation. The upstream
[Rust CSI draft](https://github.com/esp-rs/esp-hal/pull/6739) reports tests
with a different sensor and board.

Two packed captures plus one packed luminance plane total 1,536,000
external bytes. A display strip plus a 65,536-byte PSBT total 75,776
bytes if held concurrently. These are partial budgets. Measure real pitch,
alignment, DMA descriptors, decoder scratch, stacks and code. At the
experiment's 1,024-byte maximum pitch the two captures alone use 1,310,720
bytes. Never give DMA access to the wallet's memory.

## How to keep scans quick

- Keep the newest complete frame available. Discard stale work when safe.
  Do not queue frames behind a slow decode or overwrite one still in use.
  Preserve accepted fragments of an animated transfer even if a capture
  is dropped. Bound work, retry time and memory. Keep cancel responsive.
- Try reading rows directly from a stable capture. Bayer samples are color
  measurements. Validate same-resolution luminance conversion, including
  orientation and phase, on real sensor data. Compare a rolling line
  buffer with a reusable full luminance plane if random access is needed.
  Optimize copying and display traffic before trading away spatial detail.
- Look across the entire image. If the code is too dense, prefer fewer
  bytes per QR symbol and a larger on-screen code. Start trials at four
  captured pixels per QR module (one small square). Measure the useful
  range on the actual display and lens. Avoid requiring exact alignment.
- Acknowledge a valid read promptly. After repeated misses, offer a
  specific hint such as enlarging the code or reducing glare. Never
  select between competing payment codes silently. A decoded message
  still needs full transport, policy and ownership checks and explicit
  user review before signing.

## Reproduce the host experiment

```sh
node scripts/camera-budget.js
node --test tests/unit/camera-budget.test.js
```

The [synthetic tests](../../tests/unit/camera-budget.test.js) check that
the entire active area survives, including edge pixels, at nonzero buffer
offsets and with padded rows. The helper accepts a fixed uncropped
800 × 640 GBRG layout with a host pitch of 800–1,024 bytes. Views share
the original memory. Their owner must keep it stable while in use.
No luminance conversion, QR decoder or device timing runs in this helper.

In a [separate desktop comparison](https://github.com/cuddy-five/esp32p4/issues/51),
the previous reduced image plus fixed center retry recovered 46 of 64
clean corner placements. Keeping the whole frame recovered 64 of 64.
Reduced contrast and blur still caused misses for very small modules.
These were synthetic monochrome samples. Actual camera reliability and
speed remain unmeasured.

## Checklist before the first capture

Wiring facts and their status are in the
[board record](../../.github/skills/device-references/references/board-waveshare-esp32-p4-wifi6-touch-lcd-3.5.md#facts).
An unchecked box is not yet established. A checked-off list grants no
permission to power, flash or modify the board.

**First, on the development computer** (next task on
[#51](https://github.com/cuddy-five/esp32p4/issues/51); no board needed):

- [ ] Plan approved, then a `no_std` application links for
  `riscv32imafc-unknown-none-elf`. Record entry point, sections, internal
  memory use and linked components. No C6, networking, logging or persistent
  writes.

**Look at the unit, unpowered** (owner; disconnect USB and any battery):

- [ ] Photograph the board and record the printed PCB revision. The pinned
  schematic shows no revision label, so a marking cannot confirm a match; stop
  if connector J13 or other visible parts differ from it.
- [ ] Record the camera module's markings and its oscillator frequency. The
  pinned driver modes assume 24 MHz; resolve any other or unknown frequency
  before the first frame.
- [ ] Check the ribbon cable's orientation and pin 1 at J13.

**Sensor identification** (separate authorization; no image capture):

- [ ] Reviewed build keeps GPIO54, GPIO6 and the C6 SDIO link unconfigured. The
  C6 therefore runs: treat it as transmitting.
- [ ] I2C on GPIO8 (SCL) and GPIO7 (SDA). Other devices share this bus, so
  including the AXP2101 power chip: address only `0x36`, do not scan, and use
  a reviewed bus speed.
- [ ] Only read registers `0x300A` and `0x300B` (send the register address;
  write no register values); expect `0x56`, `0x47`. Sources: the pinned driver's
  [register names](https://github.com/espressif/esp-video-components/blob/48c1892af113407f118b588a1d2999ab0474bad8/esp_cam_sensor/sensors/ov5647/private_include/ov5647_regs.h)
  and [chip ID](https://github.com/espressif/esp-video-components/blob/48c1892af113407f118b588a1d2999ab0474bad8/esp_cam_sensor/sensors/ov5647/include/ov5647.h).
  Stop on any other answer or none.
- [ ] Agree beforehand how the result is reported (for example one fixed
  pass/fail line), since the first build has no logging.

**One public frame** (separate authorization; after the ID matches):

- [ ] Establish the `ESP_LDO_VO3` voltage and enable order for the D-PHY from a
  primary source.
- [ ] Choose and review the CSI and DMA code and PSRAM setup at a pinned commit.
- [ ] Confine DMA to the capture buffer and define how the receiver stops.
- [ ] Point the camera only at a public test pattern. Record the build, sensor
  mode, row pitch, frame-end and length evidence, and errors.

## Evidence for an authorized board trial

1. Match the PCB to the schematic and confirm sensor power, clock and control
   bus, and that no reset line exists. Check for the expected OV5647 ID before
   selecting its mode. Stop if the wiring, ID or silicon support differs.
   Hardware work requires separate owner authorization.
2. Assign each slot one owner at a time. Restrict DMA to the capture pool.
   Check alignment, cache synchronization and exact completion length.
   The pinned receiver assigns the configured frame size to `received_size`
   before the callback. That field alone cannot detect a truncated frame.
   Require independent frame-end, transferred-length and error evidence.
   If the driver cannot establish completeness, reject the frame.
   Never recycle a frame still being read. Drop surplus captures safely or
   stop the receiver if no slot is available. Reject incomplete frames.
3. Test public fixtures on phones and paper. Include all corners, varied
   distances, tilt, glare, dim light, screen refresh, motion, small dense
   codes and multiple visible codes. Check decoded bytes against expected
   data. Reject ambiguous or malformed inputs without producing a payment.
   Test animated transfers separately for missing or repeated fragments.
   Measure complete transfer time as well as first-fragment latency.
4. **Proposed usability targets for single codes.** In each ordinary test
   condition, aim for at least 99 of 100 presentations to decode exactly
   within one second without repositioning. Aim for a 95th percentile of
   500 ms or less from the complete symbol becoming visible to successful
   validation. Count misses as timeouts and record wrong results separately.
   Any wrong accepted payload is a blocker. Record cold start separately.
   Report stress cases individually. These targets need hardware validation.
5. Exercise missing frames, slow consumers, bad lengths, cancellation and
   reset. Measure peak internal and external usage, capture time, dropped
   frames and successful decodes. Record build, silicon, PSRAM settings,
   sensor mode and limits. Stop on corruption or unreliable DMA. Do not
   move raw buffers into memory reserved for wallet secrets.
6. For the future signer, finish scanning before recovery or signing.
   Stop the sensor and DMA, verify idle, revoke access, clear all capture
   and derived image buffers including backups, and retain only the bounded
   transaction bytes for independent validation. If shutdown or cleanup
   fails, refuse to proceed. Test isolation with synthetic markers before
   any secret processing. Keep secrets out of external PSRAM.

The prototype can proceed with public data while the owner considers
radio isolation. A camera demo cannot close the release or recovery gates.
