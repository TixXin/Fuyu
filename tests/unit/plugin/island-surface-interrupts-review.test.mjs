import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { runInNewContext } from "node:vm";
import ts from "typescript";
import {
  DEFAULT_PLUGIN_SURFACE_PREFS_STATE,
  withPluginSurfacePref,
} from "../../../src/desktop/ui/lib/plugin-surface-prefs/prefs.ts";
import { aggregateContributions } from "../../../src/desktop/ui/features/plugin-kernel/islandContributions.ts";
import { mapSurfaceSnapshot } from "../../../src/desktop/ui/features/plugin-kernel/islandSurfaceBridge.ts";
import * as dismissMod from "../../../src/desktop/ui/features/plugin-kernel/islandSurfaceDismiss.ts";
import { pageRequestKeyOf } from "../../../src/desktop/ui/features/plugin-kernel/islandSurfaceInterruptBridge.ts";

function mountUsePluginPageRequestEffect() {
  const raw = readFileSync(
    new URL("../../../src/desktop/ui/features/plugin-kernel/plugin/surfaceInterruptViews.tsx", import.meta.url),
    "utf8",
  );
  const transpiled = ts.transpileModule(raw, {
    compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022, jsx: ts.JsxEmit.ReactJSX },
  }).outputText;

  const slots = [];
  let cursor = 0;
  let pending = [];
  const react = {
    useRef(initial) {
      const index = cursor++;
      if (!(index in slots)) slots[index] = { current: initial };
      return slots[index];
    },
    useEffect(effect, deps) {
      const index = cursor++;
      const prev = slots[index];
      if (!prev || deps.some((dep, i) => !Object.is(dep, prev.deps[i]))) {
        pending.push(() => {
          prev?.cleanup?.();
          slots[index] = { deps, cleanup: effect() };
        });
      }
    },
    useSyncExternalStore(_sub, snap) {
      return snap();
    },
  };
  const exportsObj = {};
  const fakeRequire = (id) => {
    if (id === "react") return react;
    if (id === "react/jsx-runtime") return { jsx: () => null, jsxs: () => null, Fragment: "Fragment" };
    if (id === "lucide-react") return new Proxy({}, { get: () => () => null });
    if (id.includes("i18n")) return { useTranslation: () => ({ common: { close: "Close" } }) };
    if (id.includes("islandSurfaceInterruptBridge")) return { pageRequestKeyOf };
    if (id.includes("islandSurfaceDismiss")) return dismissMod;
    if (id.includes("useIslandContributions")) return { runIslandAction: () => true };
    return {};
  };
  runInNewContext(transpiled, { exports: exportsObj, module: { exports: exportsObj }, require: fakeRequire });
  const hook = exportsObj.usePluginPageRequestEffect;
  return {
    render(props) {
      cursor = 0;
      pending = [];
      hook(props);
      const effects = pending;
      pending = [];
      for (const fn of effects) fn();
    },
  };
}

test("S2: urgent requestPage does not report dismiss on initial open, records dismiss once after landing, and does not collapse on expiry", () => {
  const harness = mountUsePluginPageRequestEffect();
  const opened = [];
  const dismissed = [];
  let collapsed = 0;
  const request = {
    plugin: "@a/p",
    page: "a-page",
    urgent: true,
    reason: "Approve",
    updatedAt: 1000,
    expiresAt: 31_000,
  };
  const baseProps = {
    dnd: false,
    openPage: (target) => opened.push(target),
    collapseIsland: () => {
      collapsed += 1;
    },
    onDismiss: (req) => dismissed.push(`${req.plugin}:${req.updatedAt}`),
  };

  harness.render({ ...baseProps, request, mode: "collapsed", page: "todo" });
  assert.deepEqual(opened, ["a-page"]);
  assert.deepEqual(dismissed, []);

  harness.render({ ...baseProps, request, mode: "expanded", page: "a-page" });
  assert.deepEqual(opened, ["a-page"]);
  assert.deepEqual(dismissed, []);

  harness.render({ ...baseProps, request, mode: "collapsed", page: "a-page" });
  assert.deepEqual(dismissed, ["@a/p:1000"]);

  harness.render({ ...baseProps, request, mode: "collapsed", page: "todo" });
  assert.deepEqual(dismissed, ["@a/p:1000"]);

  const request2 = { ...request, updatedAt: 5000, expiresAt: 35_000 };
  harness.render({ ...baseProps, request: request2, mode: "collapsed", page: "todo" });
  harness.render({ ...baseProps, request: request2, mode: "expanded", page: "a-page" });
  harness.render({ ...baseProps, request: null, mode: "expanded", page: "a-page" });
  assert.equal(collapsed, 0);
  assert.deepEqual(dismissed, ["@a/p:1000"]);
});

test("M1, M2, M3, M4, M6, L5 bridge: source labels, blink gate, first-come ties, no grow leak, master switch, and non-urgent badge", () => {
  let prefs = DEFAULT_PLUGIN_SURFACE_PREFS_STATE;
  prefs = withPluginSurfacePref(prefs, "@a/first", { status: true, elevated: false, urgentPage: true });
  prefs = withPluginSurfacePref(prefs, "@b/second", { status: true, elevated: true, urgentPage: true });
  prefs = withPluginSurfacePref(prefs, "@c/off", { surface: false, status: true, urgentPage: true });

  const ownedPagesByPlugin = new Map([
    ["@a/first", new Set(["a-page"])],
    ["@b/second", new Set(["b-page"])],
    ["@c/off", new Set(["c-page"])],
  ]);

  const base = (plugin, extra) => ({
    plugin,
    line: null,
    glow: null,
    progress: null,
    hoverCard: null,
    reveal: null,
    hold: null,
    banner: null,
    wings: null,
    pageRequest: null,
    status: null,
    demotion: null,
    ...extra,
  });

  const snapshot = {
    plugins: [
      base("@a/first", {
        banner: { id: "a1", title: "First banner", tone: "info", grow: "large", actions: [], updatedAt: 1000, expiresAt: 20_000 },
        wings: { left: { text: "A" }, updatedAt: 1000, expiresAt: 3000 },
        status: { state: "running", label: "Syncing", priority: 50, blink: true, claimedAt: 1000, updatedAt: 1000, expiresAt: 60_000 },
        pageRequest: { page: "a-page", urgent: false, reason: "Review notes", updatedAt: 1000, expiresAt: 20_000 },
      }),
      base("@b/second", {
        banner: { id: "b1", title: "Second banner", tone: "warning", grow: "compact", actions: [], updatedAt: 1500, expiresAt: 20_000 },
        wings: { left: { text: "B" }, updatedAt: 1500, expiresAt: 3500 },
        status: { state: "running", label: "Later peer", priority: 50, blink: true, claimedAt: 1500, updatedAt: 1500, expiresAt: 60_000 },
      }),
      base("@c/off", {
        status: { state: "attention", label: "Must stay off", priority: 79, blink: true, claimedAt: 900, updatedAt: 900, expiresAt: 60_000 },
        pageRequest: { page: "c-page", urgent: true, reason: "Must stay off", updatedAt: 900, expiresAt: 20_000 },
      }),
    ],
    demotions: {},
    dnd: false,
    at: 2000,
  };

  const mapped = mapSurfaceSnapshot(snapshot, prefs, { now: 2000, ownedPagesByPlugin });
  assert.equal(mapped.activeBanner?.plugin, "@a/first");
  assert.equal(mapped.activeBanner?.sourceName, "@a/first");
  assert.equal(mapped.activeWings?.plugin, "@a/first");
  assert.equal(mapped.activeWings?.sourceName, "@a/first");

  assert.equal(mapped.activeStatus?.plugin, "@a/first");
  assert.equal(mapped.activeStatus?.blink, false);
  const statusContrib = mapped.contributions.find((c) => c.kind === "status");
  assert.equal(statusContrib?.plugin, "@a/first");
  assert.equal(statusContrib?.blink, undefined);
  assert.ok(statusContrib?.label.includes("@a/first") && statusContrib?.label.includes("Syncing"));

  assert.equal(mapped.activePageRequest?.plugin, "@a/first");
  assert.equal(mapped.activePageRequest?.urgent, false);
  assert.ok(mapped.contributions.some((c) => c.kind === "badge" && c.target === "a-page"));

  const aggregated = aggregateContributions(
    [[{ kind: "notice", item: "reminder" }], mapped.contributions],
    true,
  );
  assert.equal(aggregated.summaryGrow, null);
});
