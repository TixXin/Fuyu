import assert from "node:assert/strict";
import test from "node:test";
import { runSelfCheck, runtimeFeatures } from "../../../src/mobile/src/core/selfCheck.ts";

test("the self check pairs, shakes hands and echoes a message over an in-memory link", async () => {
  const result = await runSelfCheck();
  assert.equal(result.error, undefined);
  assert.equal(result.ok, true);
  assert.ok(result.ms >= 0);
});

test("node has every runtime feature the phone polyfills provide", () => {
  assert.deepEqual(runtimeFeatures(), { subtle: true, url: true, textDecoder: true });
});
