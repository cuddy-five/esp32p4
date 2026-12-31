import { pathToFileURL } from "node:url";

// Device references: Waveshare board (OV5647, panel, PSRAM) and ESP32-P4
// (HP L2MEM, CSI bypass). Interpret advertised KB and MB as binary units.
const WIDTH = 800;
const HEIGHT = 640;
const FRAME = WIDTH * HEIGHT;
const MAX_PITCH = 1024;
const L2 = 768 * 1024;
const PSRAM = 32 * 1024 * 1024;
const DISPLAY_ROW = 320 * 2;
const PSBT = 65_536; // ADR 0004, row 8

// Synthetic host experiment only. The caller must identify the actual Bayer
// phase at the first pixel. A byte count cannot detect a flipped/cropped image.
// The 1024-byte pitch cap bounds this experiment, not the sensor or DMA.
export function fullFrame(raw, { format, width, height, pitch, cropX, cropY }) {
  if (format !== "RAW8-GBRG" || width !== WIDTH || height !== HEIGHT ||
      cropX !== 0 || cropY !== 0) {
    throw new RangeError("expected uncropped 800x640 RAW8-GBRG");
  }
  if (!Number.isInteger(pitch) || pitch < WIDTH || pitch > MAX_PITCH ||
      !(raw instanceof Uint8Array) || raw.byteLength !== pitch * HEIGHT) {
    throw new RangeError("invalid RAW8 buffer or pitch");
  }

  // Borrow the capture until the last row reader finishes. These are Bayer
  // samples, so a decoder expecting luminance still needs a conversion.
  return {
    row(y) {
      if (!Number.isInteger(y) || y < 0 || y >= HEIGHT) {
        throw new RangeError("invalid RAW8 row");
      }
      const start = y * pitch;
      return raw.subarray(start, start + WIDTH);
    },
  };
}

export function cameraBudget(args) {
  if (args.length !== 0) throw new Error("Usage: node scripts/camera-budget.js");
  return [
    "OV5647 RAW8-GBRG 800x640, packed pitch 800. All counts in bytes.",
    `Nominal ceilings (not free memory)  L2 ${L2}  PSRAM ${PSRAM}`,
    "Capture alternatives, frames only",
    `  One in L2    ${FRAME}  (${L2 - FRAME} below ceiling)`,
    `  Two in L2    ${2 * FRAME}  (${2 * FRAME - L2} over ceiling)`,
    `  One in PSRAM ${FRAME}  (CSI DMA reliability unproven)`,
    `  Two in PSRAM ${2 * FRAME}  (includes one backup frame)`,
    `  Two in PSRAM at host pitch cap ${MAX_PITCH} with padding: ${2 * MAX_PITCH * HEIGHT}`,
    "Full-frame row views add 0 pixel bytes. No luminance conversion or QR decoding runs here.",
    `Optional packed 800x640 luminance plane adds ${FRAME} in PSRAM.`,
    "Other buffers by phase. Add only those live together in the same memory.",
    `  Display RGB565 320x480  ${DISPLAY_ROW * 480} full or ${DISPLAY_ROW * 16} per 16-row tile`,
    `  PSBT assembly          ${PSBT} maximum payload`,
    "Estimates exclude DMA overhead, decoder, code and stacks. No device or fit test.",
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
