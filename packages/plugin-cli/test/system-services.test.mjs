import assert from "node:assert/strict";
import { join } from "node:path";
import { test } from "node:test";
import { check } from "../src/index.mjs";
import { checkSystemServices, SYSTEM_SERVICE_NAMES } from "../src/systemServices.mjs";
import { copyFixture, editJson, writeFiles } from "./helpers.mjs";

const run = (sources, { inject = [], permissions = [], provides, replaces, slots } = {}) => {
  const result = checkSystemServices({ app: { provides, replaces, slots }, appKey: "fuyu", inject, permissions, sources });
  return { errors: result.errors.map((issue) => issue.code), warnings: result.warnings.map((issue) => issue.code) };
};

test("code that uses selection/v1 or notifications/v1 needs it injected and its permission declared", () => {
  assert.deepEqual(run("ctx.services.get(selectionV1).get()"), { errors: ["selection-inject", "selection-permission"], warnings: [] });
  assert.deepEqual(run('ctx.services.get("notifications/v1")', { inject: ["notifications/v1"], permissions: ["notifications:show"] }), { errors: [], warnings: [] });
  assert.deepEqual(run("", { inject: ["selection/v1"] }), { errors: ["selection-permission"], warnings: [] });
});

test("moving windows through windows.manage/v1 asks for windows:write on top of windows:read", () => {
  const sources = "const w = ctx.services.get(windowsManageV1); await w.snap({ id, layout: 'left-half' });";
  assert.deepEqual(run(sources, { inject: ["windows.manage/v1"], permissions: ["windows:read"] }), { errors: [], warnings: ["windows-manage-write-permission"] });
  assert.deepEqual(run(sources, { inject: ["windows.manage/v1"], permissions: ["windows:read", "windows:write"] }), { errors: [], warnings: [] });
});

test("no third-party plugin may replace the new system services", () => {
  assert.deepEqual(SYSTEM_SERVICE_NAMES, [
    "selection/v1",
    "windows.manage/v1",
    "notifications/v1",
    "capture/v1",
    "ocr/v1",
    "drag/v1",
    "biometrics/v1",
    "fuyu.desktop-widgets/v1",
    "desktop.canvas/v1",
    "settings.kv/v1",
    "agents.transcript/v1",
  ]);
  assert.deepEqual(
    run("", {
      replaces: [
        "windows.manage/v1",
        "capture/v1",
        "ocr/v1",
        "drag/v1",
        "biometrics/v1",
        "fuyu.desktop-widgets/v1",
        "desktop.canvas/v1",
        "settings.kv/v1",
        "agents.transcript/v1",
        "weather/v1",
      ],
    }).errors,
    [
      "non-replaceable",
      "non-replaceable",
      "non-replaceable",
      "non-replaceable",
      "non-replaceable",
      "non-replaceable",
      "non-replaceable",
      "non-replaceable",
      "non-replaceable",
    ],
  );
});

test("fuyu.desktop-widgets/v1 requires injection and experimental opt-in without forcing desktop:layout on own-card plugins", async () => {
  assert.deepEqual(run("ctx.services.get(desktopWidgetsV1).list()"), { errors: ["desktop-widgets-inject"], warnings: [] });
  assert.deepEqual(run("ctx.services.get(fuyuDesktopWidgetsV1).status()"), { errors: ["desktop-widgets-inject"], warnings: [] });
  assert.deepEqual(run('ctx.services.get("fuyu.desktop-widgets/v1")'), { errors: ["desktop-widgets-inject"], warnings: [] });
  assert.deepEqual(run("ctx.services.get(desktopWidgetsV1).add({ widgetId: 'note' })", { inject: ["fuyu.desktop-widgets/v1"] }), { errors: [], warnings: [] });
  assert.deepEqual(run("ctx.services.get(desktopWidgetsV1).list()", { inject: ["fuyu.desktop-widgets/v1"], permissions: ["desktop:layout"] }), { errors: [], warnings: [] });
  assert.deepEqual(run("ctx.services.provide(fuyuDesktopWidgetsV1, impl)", { provides: ["fuyu.desktop-widgets/v1"] }), { errors: [], warnings: [] });
  assert.deepEqual(run("ctx.services.get(selectionV1).get()", { provides: ["selection/v1"], permissions: ["selection:read"] }), { errors: ["selection-inject"], warnings: [] });

  const makePlugin = ({ experimental = [], permissions = [] } = {}) =>
    copyFixture("hello", (root) => {
      writeFiles(root, {
        "src/host.ts": 'import { fuyuDesktopWidgetsV1 } from "fuyu-plugin/services";\nexport const inject = ["fuyu.desktop-widgets/v1"];\nexport function apply(ctx: any) {\n  ctx.services.get(fuyuDesktopWidgetsV1);\n}\n',
      });
      editJson(join(root, "package.json"), (pkg) => {
        pkg.engines.fuyu = ">=0.3.18-beta.3";
        pkg.fuyu.inject = { required: ["fuyu.desktop-widgets/v1"] };
        if (experimental.length) pkg.fuyu.experimental = experimental;
        if (permissions.length) pkg.fuyu.permissions = permissions;
      });
    });

  const missingExp = await check(makePlugin());
  assert.equal(missingExp.ok, false);
  assert.ok(missingExp.errors.some((issue) => issue.code === "experimental"), JSON.stringify(missingExp.errors));

  const ownCardDev = await check(makePlugin({ experimental: ["fuyu.desktop-widgets/v1"] }));
  assert.equal(ownCardDev.ok, true, JSON.stringify(ownCardDev.errors));

  const ownCardMarket = await check(makePlugin({ experimental: ["fuyu.desktop-widgets/v1"] }), { allowExperimental: false });
  assert.equal(ownCardMarket.ok, false);
  assert.ok(ownCardMarket.errors.some((issue) => issue.code === "experimental"));

  const withLayout = await check(makePlugin({ experimental: ["fuyu.desktop-widgets/v1"], permissions: ["desktop:layout"] }));
  assert.equal(withLayout.ok, true, JSON.stringify(withLayout.errors));
  assert.ok(withLayout.warnings.some((issue) => issue.code === "review:sensitive" && issue.message.includes("desktop:layout")), JSON.stringify(withLayout.warnings));
});

test("capture/v1, ocr/v1, drag/v1 and biometrics/v1 require injection and permission declaration", () => {
  assert.deepEqual(run("ctx.services.get(captureV1).displays()"), { errors: ["capture-inject", "capture-permission"], warnings: [] });
  assert.deepEqual(run("ctx.services.get(captureV1).displays()", { inject: ["capture/v1"], permissions: ["capture:screen"] }), { errors: [], warnings: [] });
  assert.deepEqual(run("ctx.services.get(ocrV1).recognize({ path })"), { errors: ["ocr-inject", "ocr-permission"], warnings: [] });
  assert.deepEqual(run("ctx.services.get(ocrV1).recognize({ path })", { inject: ["ocr/v1"], permissions: ["ocr:read"] }), { errors: [], warnings: [] });
  assert.deepEqual(run("ctx.services.get(dragV1).start({ paths })"), { errors: ["drag-inject", "drag-permission"], warnings: [] });
  assert.deepEqual(run("ctx.services.get(dragV1).start({ paths })", { inject: ["drag/v1"], permissions: ["drag:files"] }), { errors: [], warnings: [] });
  assert.deepEqual(run("ctx.services.get(biometricsV1).authenticate({ reason: 'Unlock' })"), { errors: ["biometrics-inject", "biometrics-permission"], warnings: [] });
  assert.deepEqual(run("", { inject: ["biometrics/v1"] }), { errors: ["biometrics-permission"], warnings: [] });
  assert.deepEqual(run("ctx.services.get(biometricsV1).authenticate({ reason: 'Unlock' })", { inject: ["biometrics/v1"], permissions: ["biometrics:authenticate"] }), { errors: [], warnings: [] });
});

test("reading AI conversations through agents.transcript/v1 requires agents:transcript", () => {
  assert.deepEqual(run("ctx.services.get(agentsTranscriptV1).tail({ provider, sessionId })"), { errors: ["agents-transcript-inject", "agents-transcript-permission"], warnings: [] });
  assert.deepEqual(run("", { inject: ["agents.transcript/v1"] }), { errors: ["agents-transcript-permission"], warnings: [] });
  assert.deepEqual(run("ctx.services.get(agentsTranscriptV1).tail({ provider, sessionId })", { inject: ["agents.transcript/v1"], permissions: ["agents:transcript"] }), { errors: [], warnings: [] });
});

test("aboveFullscreen in ctx.windows requires windows:above-fullscreen permission", () => {
  const src = "await ctx.windows.create({ id: 'hud', aboveFullscreen: true });";
  assert.deepEqual(run(src), { errors: ["windows-above-fullscreen-permission"], warnings: [] });
  assert.deepEqual(run(src, { permissions: ["windows:above-fullscreen"] }), { errors: [], warnings: [] });
});

test("elevated island.surface/v1 placement and force reveal require explicit permissions", () => {
  const elevatedSrc = 'const s = ctx.services.get(islandSurfaceV1); s.setLine({ text: "Hi", lane: "elevated", drop: true });';
  assert.deepEqual(run(elevatedSrc, { inject: ["island.surface/v1"] }), { errors: ["island-surface-elevated-permission"], warnings: [] });
  assert.deepEqual(run(elevatedSrc, { inject: ["island.surface/v1"], permissions: ["island:surface-elevated"] }), { errors: [], warnings: [] });

  const urgentCardSrc = 'const s = ctx.services.get(islandSurfaceV1); s.setHoverCard({ title: "Hi", urgent: true });';
  assert.deepEqual(run(urgentCardSrc, { inject: ["island.surface/v1"] }), { errors: [], warnings: ["island-surface-urgent-card-permission"] });
  assert.deepEqual(run(urgentCardSrc, { inject: ["island.surface/v1"], permissions: ["island:surface-elevated"] }), { errors: [], warnings: [] });

  const forceSrc = 'const s = ctx.services.get(islandSurfaceV1); s.requestReveal({ force: true, reason: "alert" });';
  assert.deepEqual(run(forceSrc, { inject: ["island.surface/v1"] }), { errors: ["island-surface-force-reveal-permission"], warnings: [] });
  assert.deepEqual(run(forceSrc, { inject: ["island.surface/v1"], permissions: ["island:surface-force-reveal"] }), { errors: [], warnings: [] });

  const urgentPageSrc = 'const s = ctx.services.get(islandSurfaceV1); s.requestPage({ page: "mine", urgent: true });';
  assert.deepEqual(run(urgentPageSrc, { inject: ["island.surface/v1"] }), { errors: ["island-surface-urgent-page-permission"], warnings: [] });
  assert.deepEqual(run(urgentPageSrc, { inject: ["island.surface/v1"], permissions: ["island:surface-urgent-page"] }), { errors: [], warnings: [] });

  const statusSrc = 'const s = ctx.services.get(islandSurfaceV1); s.setStatus({ state: "running", label: "Busy" });';
  assert.deepEqual(run(statusSrc, { inject: ["island.surface/v1"] }), { errors: ["island-surface-status-permission"], warnings: [] });
  assert.deepEqual(run(statusSrc, { inject: ["island.surface/v1"], permissions: ["island:surface-status"] }), { errors: [], warnings: [] });

  const reactStateSrc = 'const s = ctx.services.get(islandSurfaceV1); s.setLine({ text: "Hi" }); const [status, setStatus] = useState("idle"); setStatus("done");';
  assert.deepEqual(run(reactStateSrc, { inject: ["island.surface/v1"] }), { errors: [], warnings: [] });

  const blinkSrc = 'const s = ctx.services.get(islandSurfaceV1); s.setStatus({ state: "attention", label: "Alert", blink: true });';
  assert.deepEqual(run(blinkSrc, { inject: ["island.surface/v1"], permissions: ["island:surface-status"] }), { errors: [], warnings: ["island-surface-status-blink-permission"] });
  assert.deepEqual(run(blinkSrc, { inject: ["island.surface/v1"], permissions: ["island:surface-status", "island:surface-elevated"] }), { errors: [], warnings: [] });
});

test("ambient island.surface/v1 methods require injection, island.page/v1 slot for setBadge, and forbid CSS in setTint", () => {
  const trailSrc = 'const s = ctx.services.get(islandSurfaceV1); s.setTrail({ icon: "video", label: "Join", command: "join" });';
  assert.deepEqual(run(trailSrc), { errors: ["island-surface-inject"], warnings: [] });
  assert.deepEqual(run(trailSrc, { inject: ["island.surface/v1"] }), { errors: [], warnings: [] });

  const badgeSrc = 'const s = ctx.services.get(islandSurfaceV1); s.setBadge({ page: "my-page", label: "New" });';
  assert.deepEqual(run(badgeSrc, { inject: ["island.surface/v1"] }), { errors: ["island-surface-badge-slot"], warnings: [] });
  assert.deepEqual(run(badgeSrc, { inject: ["island.surface/v1"], slots: ["island.page/v1"] }), { errors: [], warnings: [] });

  const badTintSrc = 'const s = ctx.services.get(islandSurfaceV1); s.setTint({ color: "#2266ff", className: "custom" });';
  assert.deepEqual(run(badTintSrc, { inject: ["island.surface/v1"] }), { errors: ["island-surface-tint-css"], warnings: [] });

  const badTintVarsSrc = 'const s = ctx.services.get(islandSurfaceV1); s.setTint({ color: "#2266ff", vars: { "--x": "1" } });';
  assert.deepEqual(run(badTintVarsSrc, { inject: ["island.surface/v1"] }), { errors: ["island-surface-tint-css"], warnings: [] });
});
