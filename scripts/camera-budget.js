import { pathToFileURL } from "node:url";

// Device references: Waveshare board (OV5647, panel, PSRAM) and ESP32-P4
// (HP L2MEM, CSI bypass). Interpret advertised KB and MB as binary units.
const WIDTH = 800;
const HEIGHT = 640;
const FRAME = WIDTH * HEIGHT;
const PREVIEW = FRAME / 4;
const L2 = 768 * 1024;
const PSRAM = 32 * 1024 * 1024;
const DISPLAY_ROW = 320 * 2;
const PSBT = 65_536; // ADR 0004, row 8

// Synthetic host experiment only. The caller must identify the actual Bayer
// phase at the first pixel. A byte count cannot detect a flipped/cropped image.
// The 1024-byte pitch cap bounds this experiment, not the sensor or DMA.
export function greenPreview(raw, { format, width, height, pitch, cropX, cropY }) {
  if (format !== "RAW8-GBRG" || width !== WIDTH || height !== HEIGHT ||
      cropX !== 0 || cropY !== 0) {
    throw new RangeError("expected uncropped 800x640 RAW8-GBRG");
  }
  if (!Number.isInteger(pitch) || pitch < WIDTH || pitch > 1024 ||
      !(raw instanceof Uint8Array) || raw.length !== pitch * HEIGHT) {
    throw new RangeError("invalid RAW8 buffer or pitch");
  }

  const gray = new Uint8Array(PREVIEW);
  let next = 0;
  for (let y = 0; y < HEIGHT; y += 2) {
    for (let x = 0; x < WIDTH; x += 2) {
      const i = y * pitch + x;
      // G B / R G. Average the two greens, rounding down.
      gray[next++] = (raw[i] + raw[i + pitch + 1]) >> 1;
    }
  }
  return gray;
}

export function cameraBudget(args) {
  if (args.length !== 0) throw new Error("Usage: node scripts/camera-budget.js");
  return [
    "OV5647 RAW8 800x640, minimum pitch 800. All counts in bytes.",
    `Nominal ceilings (not free memory)  L2 ${L2}  PSRAM ${PSRAM}`,
    "Capture alternatives, frames only",
    `  One in L2    ${FRAME}  (${L2 - FRAME} below ceiling)`,
    `  Two in L2    ${2 * FRAME}  (${2 * FRAME - L2} over ceiling)`,
    `  One in PSRAM ${FRAME}  (CSI DMA reliability unproven)`,
    `  Two in PSRAM ${2 * FRAME}  (includes one backup frame)`,
    `Optional reduction while retaining one frame adds ${PREVIEW} in L2 (400x320 gray8).`,
    "Other buffers by phase. Add only those live together in the same memory.",
    `  Display RGB565 320x480  ${DISPLAY_ROW * 480} full or ${DISPLAY_ROW * 16} per 16-row tile`,
    `  PSBT assembly          ${PSBT} maximum payload`,
    "Estimates exclude padding, DMA overhead, decoder, code and stacks. No device or fit test.",
  ].join("\n");
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    console.log(cameraBudget(process.argv.slice(2)));
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
