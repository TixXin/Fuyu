import assert from "node:assert/strict";
import test from "node:test";
import { DEFAULT_BEAUTIFY, beautifyHeader, beautifyLayout, normalizeBeautify } from "../../../src/desktop/ui/features/screenshot/beautify.ts";

test("a saved style is read back with bad or missing fields replaced, and it starts switched off", () => {
  assert.deepEqual(normalizeBeautify(undefined), DEFAULT_BEAUTIFY);
  assert.equal(DEFAULT_BEAUTIFY.enabled, false, "nothing changes for people who never open the panel");
  assert.deepEqual(
    normalizeBeautify({ enabled: true, background: "neon", padding: 999, radius: -4, shadow: "yes", ratio: "21:9" }),
    { enabled: true, background: "ocean", padding: 120, radius: 0, shadow: true, ratio: "free" },
  );
  assert.equal(normalizeBeautify({ padding: 37.6 }).padding, 38);
});

test("the style goes to the native side only while switched on, without the on switch itself", () => {
  assert.equal(beautifyHeader(DEFAULT_BEAUTIFY), null);
  const header = beautifyHeader({ ...DEFAULT_BEAUTIFY, enabled: true, background: "grape", ratio: "16:9" });
  assert.deepEqual(JSON.parse(decodeURIComponent(header)), { background: "grape", padding: 48, radius: 12, shadow: true, ratio: "16:9" });
});

test("the preview lays the picture out the way the native side does: padding, then the ratio, centred", () => {
  assert.deepEqual(beautifyLayout({ width: 100, height: 40 }, { padding: 0, ratio: "1:1" }), { width: 100, height: 100, left: 0, top: 30 });
  assert.deepEqual(beautifyLayout({ width: 40, height: 90 }, { padding: 0, ratio: "16:9" }), { width: 160, height: 90, left: 60, top: 0 });
  assert.deepEqual(beautifyLayout({ width: 40, height: 20 }, { padding: 10, ratio: "free" }), { width: 60, height: 40, left: 10, top: 10 });
});
