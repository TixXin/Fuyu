import assert from "node:assert/strict";
import { test } from "node:test";
import { waitUpTo } from "../../../plugins/v3/official/mobile-bridge/src/waitUpTo.ts";

test("waitUpTo returns as soon as the work settles, whether it succeeds or fails", async () => {
  const started = Date.now();
  await waitUpTo(Promise.resolve(), 5000);
  await waitUpTo(Promise.reject(new Error("x")), 5000);
  assert.ok(Date.now() - started < 1000);
});

test("waitUpTo gives up after the limit when the work never settles", async () => {
  const started = Date.now();
  await waitUpTo(new Promise(() => undefined), 60);
  const took = Date.now() - started;
  assert.ok(took >= 50 && took < 1000, String(took));
});
