import assert from "node:assert/strict";
import { test } from "node:test";
import { cameraBudget, fullFrame } from "../../scripts/camera-budget.js";

const mode = { format: "RAW8-GBRG", width: 800, height: 640, pitch: 800, cropX: 0, cropY: 0 };

test("camera budget separates capture alternatives and optional buffers", () => {
  const report = cameraBudget([]);
  assert.match(report, /not free memory.*L2 786432.*PSRAM 33554432/);
  assert.match(report, /One in L2 +512000 +\(274432 below ceiling/);
  assert.match(report, /Two in L2 +1024000 +\(237568 over ceiling/);
  assert.match(report, /One in PSRAM 512000.*DMA reliability unproven/);
  assert.match(report, /Two in PSRAM 1024000.*backup frame/);
  assert.match(report, /Two in PSRAM.*1024 with padding: 1310720/);
  assert.match(report, /row views add 0 pixel bytes/);
  assert.match(report, /800x640 luminance plane adds 512000 in PSRAM/);
  assert.doesNotMatch(report, /preview|400x320/i);
  assert.match(report, /307200 full or 10240 per 16-row tile/);
  assert.match(report, /65536 maximum payload/);
});

test("camera budget refuses file arguments without echoing them", () => {
  assert.throws(() => cameraBudget(["../input"]), /^Error: Usage: node scripts\/camera-budget\.js$/);
});

test("full frame preserves all samples and excludes padding at nonzero buffer offsets", () => {
  for (const pitch of [800, 813, 1024]) {
    const storage = new Uint8Array(17 + pitch * 640 + 9).fill(255);
    const raw = storage.subarray(17, -9);
    const expected = new Uint8Array(512000);
    for (let i = 0; i < expected.length; i++) expected[i] = i % 251;
    for (let y = 0; y < 640; y++) {
      raw.set(expected.subarray(y * 800, (y + 1) * 800), y * pitch);
    }

    const frame = fullFrame(raw, { ...mode, pitch });
    for (let y = 0; y < 640; y++) {
      const row = frame.row(y);
      assert.equal(row.buffer, storage.buffer);
      assert.equal(row.byteOffset, 17 + y * pitch);
      assert.deepEqual(row, expected.subarray(y * 800, (y + 1) * 800));
    }
  }
});

test("row access rejects invalid indices before subarray can clamp or wrap them", () => {
  const frame = fullFrame(new Uint8Array(512000), mode);
  for (const y of [-1, 640, 0.5, NaN, Infinity, "0", undefined]) {
    assert.throws(() => frame.row(y), /invalid RAW8 row/);
  }
});

test("full frame requires a complete bounded uncropped GBRG frame", () => {
  const raw = new Uint8Array(512000);
  for (const change of [
    { format: "RAW8-RGGB" }, { width: 799 }, { height: 642 }, { cropX: 1 }, { cropY: 2 },
    { cropX: undefined }, { cropY: undefined },
  ]) {
    assert.throws(() => fullFrame(raw, { ...mode, ...change }), /uncropped/);
  }
  for (const pitch of [799, 800.5, 1025]) {
    const data = new Uint8Array(pitch * 640);
    assert.throws(() => fullFrame(data, { ...mode, pitch }), /pitch/);
  }
  for (const data of [raw.subarray(1), new Uint8Array(512001), new Int8Array(512000)]) {
    assert.throws(() => fullFrame(data, mode), /buffer/);
  }
});
