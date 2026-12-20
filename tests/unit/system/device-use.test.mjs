import assert from "node:assert/strict";
import test from "node:test";
import { devicesInUse, normalizeDeviceUse, sameDeviceUse } from "../../../src/desktop/ui/features/device-use/deviceUse.ts";

test("devices in use are listed camera first", () => {
  assert.deepEqual(devicesInUse({ camera: [], microphone: [] }), []);
  assert.deepEqual(devicesInUse({ camera: [], microphone: ["Teams"] }), ["microphone"]);
  assert.deepEqual(devicesInUse({ camera: ["Zoom"], microphone: ["Zoom"] }), ["camera", "microphone"]);
});

test("unchanged readings compare equal so the island does not re-render", () => {
  assert.equal(sameDeviceUse({ camera: ["Zoom"], microphone: [] }, { camera: ["Zoom"], microphone: [] }), true);
  assert.equal(sameDeviceUse({ camera: ["Zoom"], microphone: [] }, { camera: [], microphone: ["Zoom"] }), false);
  assert.equal(sameDeviceUse({ camera: ["A", "B"], microphone: [] }, { camera: ["A"], microphone: [] }), false);
});

test("a reply that is not a pair of lists falls back to the empty reading", () => {
  const empty = { camera: [], microphone: [] };
  assert.equal(normalizeDeviceUse(null, empty), empty);
  assert.equal(normalizeDeviceUse({ camera: "Zoom" }, empty), empty);
  const reply = { camera: ["Zoom"], microphone: [] };
  assert.equal(normalizeDeviceUse(reply, empty), reply);
});
