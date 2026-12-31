# Camera feasibility with the radio attached

**Recommendation for [milestone 2](https://github.com/cuddy-five/esp32p4/issues/51).**
Start with a single public QR image. Budget two RAW8 buffers in external
PSRAM so the receiver has a spare. Give the decoder a smaller grayscale
image and draw the UI in strips. Measure one complete capture and stop
before trying a stream. This is a design and a host experiment. No camera
driver, hardware result or authorization to flash is included.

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
| Grayscale working image, 400 × 320 | 128,000 | Try in internal memory after measuring actual space. |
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

The preview, one display strip and a full 65,536-byte PSBT would use
203,776 internal bytes if live together. Measure the additional decoder
workspace, stack high-water marks, metadata, alignment, descriptors and
other allocations. Budget by actual pitch × height for each DMA slot.
A size estimate cannot prove fit, throughput or safe memory access.

## Reproduce the host experiment

```sh
node scripts/camera-budget.js
node --test tests/unit/camera-budget.test.js
```

The [synthetic test](../../tests/unit/camera-budget.test.js) takes the two
green samples of each 2 × 2 GBRG cell and averages them, ignoring padding.
This produces one quarter as many pixels without a full RGB conversion.
The helper accepts only the stated format and dimensions, zero crop and
an integer pitch of 800–1,024 bytes. This cap is a host test assumption.
A mismatched Bayer phase or flipped frame can invalidate the interpretation.
No QR decoder runs here.

## Evidence for an authorized board trial

1. Match the PCB to the schematic and confirm sensor power, clock, control
   bus and reset. Check for the expected OV5647 ID before selecting its
   mode. Stop if the wiring, ID or silicon support differs. Hardware work
   requires separate owner authorization.
2. Assign each slot one owner at a time. Restrict DMA to the capture pool.
   Check alignment, cache synchronization and exact completion length.
   The pinned receiver assigns the configured frame size to `received_size`
   before the callback. That field alone cannot detect a truncated frame.
   Require independent frame-end, transferred-length and error evidence.
   If the driver cannot establish completeness, reject the frame.
   Never recycle a frame still being read. Drop surplus captures safely or
   stop the receiver if no slot is available. Reject incomplete frames.
3. Use known public codes at different sizes, angles, distances and lighting.
   Compare the reduced image with a full-resolution crop from the retained
   frame. Check the decoded bytes against the original fixture. Preserve
   the quiet zone. If dense codes lose detail, try smaller QR payloads or
   decode a bounded crop before increasing resolution.
4. Exercise missing frames, slow consumers, bad lengths, cancellation and
   reset. Measure peak internal and external usage, capture time, dropped
   frames and successful decodes. Record build, silicon, PSRAM settings,
   sensor mode and limits. Stop on corruption or unreliable DMA. Do not
   move raw buffers into memory reserved for wallet secrets.
5. For the future signer, finish scanning before recovery or signing.
   Stop the sensor and DMA, verify idle, revoke access, clear all capture
   and preview buffers including backups, and retain only the bounded
   transaction bytes for independent validation. If shutdown or cleanup
   fails, refuse to proceed. Test isolation with synthetic markers before
   any secret processing. Keep secrets out of external PSRAM.

The prototype can proceed with public data while the owner considers
radio isolation. A camera demo cannot close the release or recovery gates.
