import assert from "node:assert/strict";
import { test } from "node:test";
import { assembleFrame } from "../../../src/desktop/ui/features/screenshot/frame/assembleFrame.ts";

const pixels = (length) => Uint8Array.from({ length }, (_, at) => at * 7);
const parts = (frame, size) => async (part) => frame.slice(part * size, (part + 1) * size).buffer;

test("parts are put back together in order, the last one shorter", async () => {
  const frame = pixels(3 * 5 * 4);
  const asked = [];
  const getPart = parts(frame, 16);
  const whole = await assembleFrame((part) => { asked.push(part); return getPart(part); }, async () => ({ width: 3, height: 5 }));
  assert.deepEqual(new Uint8Array(whole), frame);
  assert.deepEqual(asked, [0, 1, 2, 3]);
});

test("the size is read after the first part, once the screen is captured", async () => {
  const order = [];
  const frame = pixels(16);
  await assembleFrame(async () => { order.push("part"); return frame.buffer; }, async () => { order.push("size"); return { width: 2, height: 2 }; });
  assert.deepEqual(order, ["part", "size"]);
});

test("a frame that fits in one part is handed on without copying", async () => {
  const frame = pixels(16).buffer;
  assert.equal(await assembleFrame(async () => frame, async () => ({ width: 2, height: 2 })), frame);
});

test("a screenshot that ends halfway is an error, not a half-empty picture", async () => {
  const frame = pixels(16);
  await assert.rejects(assembleFrame(async (part) => (part === 0 ? frame.buffer : new ArrayBuffer(0)), async () => ({ width: 4, height: 4 })), /cut short/);
});
