import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { LEGACY_BUILTIN_RUST_CALLERS, startHost } from "@fuyu/plugin-base/host";
import * as services from "@fuyu/plugin-services";
import {
  buildCanvasContributorRecord,
  normalizeEnsureAddGrantParams,
  normalizeMediaGrantParams,
  normalizePickMediaParams,
  normalizeSyncOwnedWidgetsParams,
} from "../../../src/desktop/ui/features/plugin-kernel/host/desktopCanvasHost.mjs";
import {
  SETTINGS_KV_KEY_PERMISSIONS,
  authorizeSettingsKvKey,
  normalizeSettingsCasParams,
} from "../../../src/desktop/ui/features/plugin-kernel/host/settingsKvHost.mjs";
import {
  BUILTINS,
  createMockDesktopRust,
  pluginManifest,
  writeJson,
} from "../timer/desktop-widgets-service-harness.mjs";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");

const L0_MOVED_SERVICES = [
  "system-context/v1",
  "system-control/v1",
  "pointer-monitor/v1",
  "selection/v1",
  "mobile-grants/v1",
  "computer-control/v1",
  "input/v1",
  "windows.manage/v1",
  "notifications/v1",
  "capture/v1",
  "ocr/v1",
  "drag/v1",
];

const cleanup = [];
after(async () => {
  for (const step of cleanup.splice(0).reverse()) await step();
});

function makeTempDir(prefix) {
  const dir = mkdtempSync(join(tmpdir(), prefix));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  return dir;
}

test("desktopCanvasHost and settingsKvHost pure validators enforce strict schemas, hex grant ids, contributor sanitization, and settings key allowlists", () => {
  assert.deepEqual(normalizePickMediaParams({ mode: "file" }), { mode: "file" });
  assert.deepEqual(normalizePickMediaParams({ mode: "folder" }), { mode: "folder" });
  assert.throws(() => normalizePickMediaParams({ mode: "disk" }), { code: "bad-params" });
  assert.throws(() => normalizePickMediaParams({ mode: "file", extra: true }), { code: "bad-params" });

  assert.deepEqual(normalizeMediaGrantParams({ grantId: "0123456789abcdef" }, "listMedia"), {
    grantId: "0123456789abcdef",
  });
  assert.throws(() => normalizeMediaGrantParams({ grantId: "../etc/passwd" }, "listMedia"), { code: "bad-params" });
  assert.throws(() => normalizeMediaGrantParams({ grantId: "0123456789ABCDEF" }, "removeMedia"), { code: "bad-params" });

  assert.deepEqual(normalizeEnsureAddGrantParams({ pluginId: "@ann/clock", prompt: true }), {
    pluginId: "@ann/clock",
    prompt: true,
  });
  assert.deepEqual(normalizeEnsureAddGrantParams({ pluginId: "@ann/clock" }), {
    pluginId: "@ann/clock",
    prompt: false,
  });
  assert.throws(() => normalizeEnsureAddGrantParams({ pluginId: "" }), { code: "bad-params" });
  assert.throws(() => normalizeEnsureAddGrantParams({ pluginId: "@ann/clock", pluginName: "Spoof" }), {
    code: "bad-params",
  });

  assert.deepEqual(
    normalizeSyncOwnedWidgetsParams({ ownedWidgets: { "@ann/clock": ["card", " dial "] } }),
    { "@ann/clock": ["card", "dial"] },
  );
  assert.throws(() => normalizeSyncOwnedWidgetsParams({ ownedWidgets: [] }), { code: "bad-params" });
  assert.throws(
    () => normalizeSyncOwnedWidgetsParams({ ownedWidgets: { "@ann/clock": ["../evil"] } }),
    { code: "bad-params" },
  );

  const contributor = buildCanvasContributorRecord(
    {
      options: {
        id: "@ann/clock",
        [SOURCE]: {
          source: "market",
          root: "/secret/internal/path",
          declared: {
            kind: "desktop-widget",
            permissions: ["desktop:layout", "system:read"],
            desktopWidgets: { defaultSize: "m", widgets: ["clock-face"] },
            displayName: { "zh-CN": "时钟", en: "Clock" },
          },
          clients: [{ window: "desktop" }],
        },
      },
    },
    { sourceSymbol: SOURCE, tierSymbol: TIER },
  );
  assert.deepEqual(contributor, {
    id: "@ann/clock",
    active: true,
    restricted: false,
    hasLayoutPermission: true,
    hasSystemRead: true,
    canPlaceDesktopWidgets: true,
    ownedWidgetIds: ["clock-face"],
    defaultSize: "m",
    displayName: { "zh-CN": "时钟", en: "Clock" },
  });
  assert.equal("root" in contributor, false);

  assert.deepEqual(SETTINGS_KV_KEY_PERMISSIONS, {
    "fuyu-desktop-widgets": "settings:desktop-widgets",
  });
  assert.equal(authorizeSettingsKvKey("fuyu-desktop-widgets", ["settings:desktop-widgets"]), "settings:desktop-widgets");
  assert.throws(() => authorizeSettingsKvKey("fuyu-desktop-widgets", []), { code: "permission-undeclared" });
  for (const forbiddenKey of [
    "fuyu-settings",
    "fuyu-market-plugins",
    "fuyu-agent-approval",
    "fuyu-plugin-storage",
    "fuyu-actions",
  ]) {
    assert.throws(
      () => authorizeSettingsKvKey(forbiddenKey, ["settings:desktop-widgets"]),
      { code: "forbidden" },
      forbiddenKey,
    );
  }

  assert.deepEqual(
    normalizeSettingsCasParams({
      key: "fuyu-desktop-widgets",
      before: null,
      expectedVersion: 2,
      after: '{"enabled":true}',
    }),
    {
      key: "fuyu-desktop-widgets",
      before: null,
      expectedVersion: 2,
      after: '{"enabled":true}',
    },
  );
  assert.throws(() => normalizeSettingsCasParams({ key: "fuyu-desktop-widgets", after: 123 }), {
    code: "bad-params",
  });
  assert.throws(
    () => normalizeSettingsCasParams({ key: "fuyu-desktop-widgets", after: "{}", expectedVersion: -1 }),
    { code: "bad-params" },
  );
});

test("disabling device-events stops only device-events while plugin-kernel keeps all 12 L0 system services and new primitive services running with unchanged permissions", async () => {
  assert.equal(LEGACY_BUILTIN_RUST_CALLERS.includes("device-events"), false);
  assert.equal(LEGACY_BUILTIN_RUST_CALLERS.includes("desktop-widgets"), false);
  for (const rustMethod of ["desktopWidgets.pickMedia", "desktopWidgets.listMedia", "desktopWidgets.removeMedia"]) {
    assert.ok(services.RUST_METHODS.includes(rustMethod), `${rustMethod} must be registered in RUST_METHODS`);
  }

  const root = makeTempDir("kernel-primitives-off-");
  const mock = createMockDesktopRust();
  const baseCall = mock.rpc.call.bind(mock.rpc);
  mock.rpc.call = async (method, params) => {
    if (method === "systemControl.levels") return { volume: 55, muted: false, brightness: 80 };
    if (method === "systemContext.snapshot") return { locked: false, fullscreen: false, dnd: false };
    if (method === "capture.permissions") return { granted: false, osReady: true };
    if (method === "drag.permissions") return { granted: false };
    if (method === "systemContext.watch" || method === "systemControl.watch") return null;
    return baseCall(method, params);
  };

  writeJson(
    root,
    "packages/@ann/sys-reader/package.json",
    pluginManifest("@ann/sys-reader", {
      slots: [],
      withClient: false,
      desktopWidgets: null,
      experimental: [],
      permissions: ["system:read"],
    }),
  );
  writeJson(root, "packages/@ann/sys-reader/icon.svg", "<svg/>");
  writeJson(
    root,
    "packages/@ann/sys-reader/host.mjs",
    `import { systemControlV1, captureV1 } from ${JSON.stringify(import.meta.resolve("@fuyu/plugin-services"))};
export const inject = ["clients", "system-control/v1", "capture/v1"];
export function apply(ctx) {
  const sys = ctx.services.get(systemControlV1);
  const cap = ctx.services.get(captureV1);
  ctx.clients.handle("levels", () => sys.levels());
  ctx.clients.handle("setVolume", () => sys.setVolume({ level: 30 }));
  ctx.clients.handle("captureDisplays", () => cap.displays());
}
`,
  );
  writeFileSync(
    join(root, "data-plugins.yml"),
    '- id: device-events\n  disabled: true\n- id: "@ann/sys-reader"\n  source: market\n',
  );
  const dataDir = join(root, "data");
  writeJson(dataDir, "plugins.yml", readFileSync(join(root, "data-plugins.yml"), "utf8"));
  writeJson(
    join(dataDir, "packages/@ann/sys-reader"),
    "package.json",
    JSON.parse(readFileSync(join(root, "packages/@ann/sys-reader/package.json"), "utf8")),
  );
  writeJson(join(dataDir, "packages/@ann/sys-reader"), "icon.svg", "<svg/>");
  writeJson(
    join(dataDir, "packages/@ann/sys-reader"),
    "host.mjs",
    readFileSync(join(root, "packages/@ann/sys-reader/host.mjs"), "utf8"),
  );

  const host = await startHost({
    dir: dataDir,
    builtins: BUILTINS,
    rpc: mock.rpc,
    watch: true,
    enableWorkerPool: false,
    memorySampling: false,
  });
  cleanup.push(() => host.stop());
  await host.settle();

  const statusOf = (id) => host.status().find((entry) => entry.id === id);
  assert.equal(statusOf("device-events")?.state, "disabled");
  assert.equal(statusOf("plugin-kernel")?.state, "running");

  const providedByKernel = new Map(host.services().map((item) => [item.name, item.plugin]));
  for (const svcName of [...L0_MOVED_SERVICES, "desktop.canvas/v1", "settings.kv/v1", "kernel.notices/v1", "kernel.countdowns/v1"]) {
    assert.equal(providedByKernel.get(svcName), "plugin-kernel", `${svcName} must be owned by plugin-kernel`);
  }

  const levels = await host.ctx.clients.call("@ann/sys-reader", "levels", {}, "island");
  assert.deepEqual(levels, { volume: 55, muted: false, brightness: 80 });
  await assert.rejects(
    () => host.ctx.clients.call("@ann/sys-reader", "setVolume", {}, "island"),
    { code: "permission-undeclared" },
  );
  await assert.rejects(
    () => host.ctx.clients.call("@ann/sys-reader", "captureDisplays", {}, "island"),
    { code: "permission-undeclared" },
  );
});
