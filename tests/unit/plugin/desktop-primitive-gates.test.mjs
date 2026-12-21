import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import {
  NON_REPLACEABLE_SERVICES,
  RESTRICTED_BLOCKED_SERVICES,
  startHost,
} from "@fuyu/plugin-base/host";
import { checkSystemServices } from "../../../packages/plugin-cli/src/systemServices.mjs";
import { PERMISSIONS, validateManifest } from "../../../packages/plugin-manifest/src/index.mjs";
import { review } from "../../../packages/plugin-review/src/review.mjs";
import * as services from "@fuyu/plugin-services";
import {
  BUILTINS,
  PROBE_DESKTOP,
  PROBE_HOST,
  RETINA_DISPLAY,
  SECOND_DISPLAY,
  createMockDesktopRust,
  pluginManifest,
  until,
  writeJson,
} from "../timer/desktop-widgets-service-harness.mjs";

const REPO_ROOT = fileURLToPath(new URL("../../../", import.meta.url));

const cleanup = [];
after(async () => {
  for (const step of cleanup.splice(0).reverse()) await step();
});

function makeTempDir(prefix) {
  const dir = mkdtempSync(join(tmpdir(), prefix));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  return dir;
}

test("desktop.canvas/v1 and settings.kv/v1 enforce all 4 pillars (equal-rights permissions, restricted blocking, access records, CLI and review rules) and power desktop-widgets with zero ctx.rust or ctx.loader", async () => {
  for (const perm of ["desktop:media", "settings:desktop-widgets"]) {
    assert.ok(PERMISSIONS.includes(perm), perm);
  }
  for (const svc of ["desktop.canvas/v1", "settings.kv/v1"]) {
    assert.ok(services.SERVICES.includes(svc), svc);
    assert.ok(NON_REPLACEABLE_SERVICES.includes(svc), svc);
    assert.ok(RESTRICTED_BLOCKED_SERVICES.includes(svc), svc);
  }

  for (const rel of [
    "src/desktop/ui/features/desktop-widgets/host/index.mjs",
    "src/desktop/ui/features/desktop-widgets/host/stateSync.mjs",
    "src/desktop/ui/features/desktop-widgets/host/ownedWidgets.mjs",
    "src/desktop/ui/features/device-events/host/index.mjs",
  ]) {
    const text = readFileSync(join(REPO_ROOT, rel), "utf8");
    assert.equal(/\bctx\??\.rust\b/.test(text), false, `${rel} must not reference ctx.rust`);
    if (rel.includes("desktop-widgets/host/")) {
      assert.equal(/\bctx\??\.loader\b/.test(text), false, `${rel} must not reference ctx.loader`);
    }
  }

  const cliCheck = (sources, { inject = [], permissions = [], replaces } = {}) => {
    const res = checkSystemServices({ app: { replaces }, appKey: "fuyu", inject, permissions, sources });
    return { errors: res.errors.map((e) => e.code), warnings: res.warnings.map((w) => w.code) };
  };
  assert.deepEqual(cliCheck("ctx.services.get(desktopCanvasV1).displays()"), {
    errors: ["desktop-canvas-inject", "desktop-canvas-permission", "desktop-canvas-bounds-permission"],
    warnings: [],
  });
  assert.deepEqual(
    cliCheck("ctx.services.get(desktopCanvasV1).displays()", {
      inject: ["desktop.canvas/v1"],
      permissions: ["desktop:bounds"],
    }),
    { errors: ["desktop-canvas-bounds-permission"], warnings: [] },
  );
  assert.deepEqual(
    cliCheck("ctx.services.get(desktopCanvasV1).displays()", {
      inject: ["desktop.canvas/v1"],
      permissions: ["desktop:bounds", "system:read"],
    }),
    { errors: [], warnings: [] },
  );
  assert.deepEqual(
    cliCheck("ctx.services.get(desktopCanvasV1).pickMedia({ mode: 'file' })", {
      inject: ["desktop.canvas/v1"],
      permissions: ["desktop:bounds"],
    }),
    { errors: ["desktop-canvas-media-permission"], warnings: [] },
  );
  assert.deepEqual(
    cliCheck("ctx.services.get(desktopCanvasV1).pickMedia({ mode: 'file' })", {
      inject: ["desktop.canvas/v1"],
      permissions: ["desktop:media"],
    }),
    { errors: [], warnings: [] },
  );
  assert.deepEqual(cliCheck("ctx.services.get(settingsKvV1).get({ key: 'fuyu-desktop-widgets' })"), {
    errors: ["settings-kv-inject", "settings-kv-permission"],
    warnings: [],
  });
  assert.deepEqual(
    cliCheck("ctx.services.get(settingsKvV1).get({ key: 'fuyu-desktop-widgets' })", {
      inject: ["settings.kv/v1"],
      permissions: ["settings:desktop-widgets"],
    }),
    { errors: [], warnings: [] },
  );
  assert.deepEqual(cliCheck("", { replaces: ["desktop.canvas/v1", "settings.kv/v1"] }).errors, [
    "non-replaceable",
    "non-replaceable",
  ]);

  const reviewDir = makeTempDir("review-e125-8-");
  const pkg = {
    name: "@ann/media-canvas",
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: "github:ann/media-canvas",
    engines: { fuyu: ">=0.3.19-beta.6" },
    fuyu: {
      manifest: 1,
      displayName: { "zh-CN": "画布媒体", en: "Canvas Media" },
      description: { "zh-CN": "测试", en: "Test" },
      icon: "icon.svg",
      categories: ["utilities"],
      host: "host.mjs",
      inject: { required: ["desktop.canvas/v1", "settings.kv/v1"] },
      permissions: ["desktop:media", "settings:desktop-widgets"],
    },
  };
  assert.equal(validateManifest(pkg).ok, true);
  writeJson(reviewDir, "package.json", pkg);
  writeJson(reviewDir, "icon.svg", "<svg/>");
  writeJson(reviewDir, "host.mjs", "export function apply() {}\n");
  const reviewed = review({ newDir: reviewDir });
  assert.equal(reviewed.tier, "yellow");
  assert.ok(reviewed.findings.some((f) => f.detail === "desktop:media" && f.tier === "yellow"));
  assert.ok(reviewed.findings.some((f) => f.detail === "settings:desktop-widgets" && f.tier === "yellow"));

  const root = makeTempDir("kernel-primitives-e2e-");
  const mock = createMockDesktopRust();
  const baseCall = mock.rpc.call.bind(mock.rpc);
  mock.rpc.call = async (method, params) => {
    if (method === "desktopWidgets.pickMedia") {
      return {
        grantId: "0123456789abcdef",
        mode: params.mode,
        label: "wallpaper.png",
        count: 1,
        paths: ["/desktop-media/0123456789abcdef/0"],
      };
    }
    if (method === "desktopWidgets.listMedia") {
      return {
        grantId: params.grantId,
        mode: "file",
        label: "wallpaper.png",
        count: 1,
        paths: [`/desktop-media/${params.grantId}/0`],
      };
    }
    if (method === "desktopWidgets.removeMedia") {
      return true;
    }
    return baseCall(method, params);
  };

  const dataDir = join(root, "data");
  const servicesUrl = import.meta.resolve("@fuyu/plugin-services");

  writeJson(join(root, "own-card"), "package.json", pluginManifest("@ann/own-card"));
  writeJson(join(root, "own-card"), "icon.svg", "<svg/>");
  writeJson(join(root, "own-card"), "host.mjs", PROBE_HOST);
  writeJson(join(root, "own-card"), "desktop.mjs", PROBE_DESKTOP);

  writeJson(
    join(dataDir, "packages/@ann/bounds-media"),
    "package.json",
    pluginManifest("@ann/bounds-media", {
      slots: [],
      withClient: false,
      desktopWidgets: null,
      experimental: [],
      permissions: ["desktop:bounds", "desktop:media", "system:read"],
    }),
  );
  writeJson(join(dataDir, "packages/@ann/bounds-media"), "icon.svg", "<svg/>");
  writeJson(
    join(dataDir, "packages/@ann/bounds-media"),
    "host.mjs",
    `import { desktopCanvasV1, settingsKvV1 } from ${JSON.stringify(servicesUrl)};
export const inject = ["clients", "desktop.canvas/v1", "settings.kv/v1"];
export function apply(ctx) {
  const canvas = ctx.services.get(desktopCanvasV1);
  const kv = ctx.services.get(settingsKvV1);
  ctx.clients.handle("displays", () => canvas.displays());
  ctx.clients.handle("state", () => canvas.state());
  ctx.clients.handle("pickMedia", (p) => canvas.pickMedia(p));
  ctx.clients.handle("listMedia", (p) => canvas.listMedia(p));
  ctx.clients.handle("removeMedia", (p) => canvas.removeMedia(p));
  ctx.clients.handle("subGrant", () => { canvas.on("grantDecision", () => {}); return true; });
  ctx.clients.handle("readKv", (p) => kv.get(p));
  ctx.clients.handle("subKv", () => { kv.on("changed", () => {}); return true; });
}
`,
  );

  writeJson(
    join(dataDir, "packages/@ann/manual-untrusted"),
    "package.json",
    pluginManifest("@ann/manual-untrusted", {
      slots: [],
      withClient: false,
      desktopWidgets: null,
      experimental: [],
      permissions: ["desktop:bounds", "desktop:layout", "desktop:media", "settings:desktop-widgets"],
    }),
  );
  writeJson(join(dataDir, "packages/@ann/manual-untrusted"), "icon.svg", "<svg/>");
  writeJson(join(dataDir, "packages/@ann/manual-untrusted"), "host.mjs", "export function apply() {}\n");

  writeJson(
    dataDir,
    "plugins.yml",
    [
      '- id: "@ann/own-card"\n  source: dev\n  path: ../own-card\n',
      '- id: "@ann/bounds-media"\n  source: market\n',
      '- id: "@ann/manual-untrusted"\n  source: manual\n',
    ].join(""),
  );

  const host = await startHost({
    dir: dataDir,
    builtins: BUILTINS,
    rpc: mock.rpc,
    locale: "zh-CN",
    enableWorkerPool: false,
    memorySampling: false,
  });
  cleanup.push(() => host.stop());
  await host.settle();

  const displaysRes = await host.ctx.clients.call("@ann/bounds-media", "displays", {}, "island");
  assert.equal(displaysRes.displays.length, 2);
  assert.equal(displaysRes.displays[0].monitorKey, RETINA_DISPLAY.monitorKey);
  assert.equal(displaysRes.displays[1].monitorKey, SECOND_DISPLAY.monitorKey);

  const picked = await host.ctx.clients.call("@ann/bounds-media", "pickMedia", { mode: "file" }, "island");
  assert.equal(picked.grantId, "0123456789abcdef");
  assert.deepEqual(picked.paths, ["/desktop-media/0123456789abcdef/0"]);
  assert.equal("rootPath" in picked, false);

  const listed = await host.ctx.clients.call("@ann/bounds-media", "listMedia", { grantId: "0123456789abcdef" }, "island");
  assert.equal(listed.count, 1);
  const removed = await host.ctx.clients.call("@ann/bounds-media", "removeMedia", { grantId: "0123456789abcdef" }, "island");
  assert.deepEqual(removed, { removed: true });

  await assert.rejects(
    () => host.ctx.clients.call("@ann/bounds-media", "state", {}, "island"),
    { code: "permission-undeclared" },
  );
  await assert.rejects(
    () => host.ctx.clients.call("@ann/bounds-media", "subGrant", {}, "island"),
    { code: "permission-undeclared" },
  );
  await assert.rejects(
    () => host.ctx.clients.call("@ann/bounds-media", "readKv", { key: "fuyu-desktop-widgets" }, "island"),
    { code: "permission-undeclared" },
  );
  await assert.rejects(
    () => host.ctx.clients.call("@ann/bounds-media", "subKv", {}, "island"),
    { code: "permission-undeclared" },
  );

  await assert.rejects(
    () => host.serviceHub.invoke("desktop.canvas/v1", "displays", {}, { window: "peer", plugin: "@ann/manual-untrusted" }),
    { code: "forbidden" },
  );
  await assert.rejects(
    () => host.serviceHub.invoke("settings.kv/v1", "get", { key: "fuyu-desktop-widgets" }, { window: "peer", plugin: "@ann/manual-untrusted" }),
    { code: "forbidden" },
  );

  const added = await host.ctx.clients.call("@ann/own-card", "add", { widgetId: "card", size: "s" }, "desktop");
  assert.equal(added.placed, true);
  assert.equal(mock.grantPrompts[0]?.pluginName, "组件-@ann/own-card");

  mock.setExternalRaw(JSON.stringify({ enabled: true, monitorKey: RETINA_DISPLAY.monitorKey, locked: false, widgets: [] }));
  assert.ok(
    await until(async () => {
      const evs = await host.ctx.clients.call("@ann/own-card", "events", {}, "desktop");
      return evs.some((e) => e.type === "instanceRemoved");
    }),
  );

  const boundsAccess = host.access("@ann/bounds-media").kinds.services.find((s) => s.name === "desktop.canvas/v1");
  assert.ok(boundsAccess, "desktop.canvas/v1 usage must be recorded in host.access()");
  for (const method of ["displays", "pickMedia", "listMedia", "removeMedia"]) {
    assert.ok(boundsAccess.detail.includes(method), `missing ${method} in access record`);
  }
  const dwCanvasAccess = host.access("desktop-widgets").kinds.services.find((s) => s.name === "desktop.canvas/v1");
  const dwKvAccess = host.access("desktop-widgets").kinds.services.find((s) => s.name === "settings.kv/v1");
  assert.ok(dwCanvasAccess, "desktop-widgets usage of desktop.canvas/v1 must be recorded");
  assert.ok(dwKvAccess, "desktop-widgets usage of settings.kv/v1 must be recorded");
});
