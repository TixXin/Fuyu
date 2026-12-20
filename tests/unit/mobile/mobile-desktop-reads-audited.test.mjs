import assert from "node:assert/strict";
import { test } from "node:test";
import { desktopSurface } from "../../../plugins/v3/official/mobile-bridge/src/desktopSurface.ts";
import { SurfaceHub } from "../../../plugins/v3/official/mobile-bridge/src/surfaces.ts";
import { actionTitle } from "../../../src/desktop/ui/features/device-events/host/mobileGrantsHost.mjs";

const WINDOW = { windowId: 7, pid: 70, appName: "Notes", bundleOrExe: "notes", title: "Secret plans", bounds: { x: 0, y: 0, width: 400, height: 300 }, isFocused: true, isMinimized: false, restricted: false };

function setup() {
  const recorded = [];
  const grants = {
    surfaces: async () => ({ plugins: [] }),
    grants: async () => ({ grants: [{ pluginId: "builtin:desktop", read: true, write: false, control: true, builtin: true, updatedAt: 1 }] }),
    authorize: async () => ({ allowed: true }),
    record: async (site) => {
      recorded.push(site);
      return { allowed: true };
    },
    audit: async () => ({ entries: [] }),
    revoke: async () => ({ grants: [] }),
    on: () => () => undefined,
  };
  const computer = {
    permissions: async () => ({ readDeclared: true, controlDeclared: true, controlGranted: false }),
    listWindows: async () => ({ windows: [WINDOW] }),
    snapshot: async ({ windowId }) => ({ generationId: "g1", windowId, takenAt: 1, elapsedMs: 1, truncated: false, nodes: [{ ref: "@1", role: "staticText", name: "Draft", value: "private", bounds: { x: 0, y: 0, width: 50, height: 20 }, actions: ["focus"], enabled: true, focused: false }] }),
    captureWindow: async () => ({ mime: "image/jpeg", width: 10, height: 10, base64: "AAAA" }),
    act: async () => ({ ok: false, errorCode: "NO_PERMISSION" }),
    stop: async () => ({ stopped: true, until: 0 }),
  };
  const hub = new SurfaceHub(grants);
  hub.addBuiltin(desktopSurface(computer));
  return { hub, recorded };
}

const call = (hub, method, params = {}) => hub.call({ plugin: "builtin:desktop", surface: "desktop", method, params }, "dev-1", "lan");

test("listing windows and reading their interface text leave an audit record, like a screenshot does", async () => {
  const { hub, recorded } = setup();
  await call(hub, "windows");
  await call(hub, "snapshot", { windowId: 7 });
  await call(hub, "capture", { windowId: 7 });
  await new Promise((resolve) => setImmediate(resolve));
  assert.deepEqual(recorded.map((site) => [site.plugin, site.level, site.method, site.outcome]), [
    ["builtin:desktop", "control", "windows", "succeeded"],
    ["builtin:desktop", "control", "snapshot", "succeeded"],
    ["builtin:desktop", "control", "capture", "succeeded"],
  ]);
});

test("the plain status check stays out of the audit trail", async () => {
  const { hub, recorded } = setup();
  await call(hub, "status");
  await new Promise((resolve) => setImmediate(resolve));
  assert.deepEqual(recorded, []);
});

test("the island names both reads in plain words in both languages", () => {
  for (const method of ["windows", "snapshot"]) {
    for (const lang of ["zh-CN", "en"]) assert.notEqual(actionTitle("builtin:desktop", method, lang), method);
  }
});
