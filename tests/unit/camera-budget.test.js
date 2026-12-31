import assert from "node:assert/strict";
import { test } from "node:test";
import { cameraBudget, greenPreview } from "../../scripts/camera-budget.js";

const mode = { format: "RAW8-GBRG", width: 800, height: 640, pitch: 800, cropX: 0, cropY: 0 };

test("camera budget separates capture alternatives and optional buffers", () => {
  const report = cameraBudget([]);
  assert.match(report, /not free memory.*L2 786432.*PSRAM 33554432/);
  assert.match(report, /One in L2 +512000 +\(274432 below ceiling/);
  assert.match(report, /Two in L2 +1024000 +\(237568 over ceiling/);
  assert.match(report, /One in PSRAM 512000.*DMA reliability unproven/);
  assert.match(report, /Two in PSRAM 1024000.*backup frame/);
  assert.match(report, /Optional reduction.*128000 in L2/);
  assert.match(report, /307200 full or 10240 per 16-row tile/);
  assert.match(report, /65536 maximum payload/);
});

test("camera budget refuses file arguments without echoing them", () => {
  assert.throws(() => cameraBudget(["../input"]), /^Error: Usage: node scripts\/camera-budget\.js$/);
});

test("green reduction skips red, blue and row padding through the last pixel", () => {
  const pitch = 813;
  const raw = new Uint8Array(pitch * 640).fill(255);
  for (let y = 0; y < 640; y++) {
    for (let x = y % 2; x < 800; x += 2) raw[y * pitch + x] = 0;
  }
  raw.set([200, 255, 2], 0);
  raw[pitch + 1] = 255;
  raw[639 * pitch + 799] = 100;
  const expected = new Uint8Array(128000);
  expected.set([227, 1]);
  expected[127999] = 50;
  assert.deepEqual(greenPreview(raw, { ...mode, pitch }), expected);
});

test("green reduction requires a complete bounded uncropped GBRG frame", () => {
  const raw = new Uint8Array(512000);
  assert.equal(greenPreview(raw, mode).length, 128000);
  for (const change of [
    { format: "RAW8-RGGB" }, { width: 799 }, { height: 642 }, { cropX: 1 }, { cropY: 2 },
  ]) {
    assert.throws(() => greenPreview(raw, { ...mode, ...change }), /uncropped/);
  }
  for (const pitch of [799, 800.5, 1025]) {
    const data = new Uint8Array(pitch * 640);
    assert.throws(() => greenPreview(data, { ...mode, pitch }), /pitch/);
  }
  for (const data of [raw.subarray(1), new Uint8Array(512001), new Int8Array(512000)]) {
    assert.throws(() => greenPreview(data, mode), /buffer/);
  }
});
