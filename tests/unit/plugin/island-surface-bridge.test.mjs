import assert from "node:assert/strict";
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { SlotItems } from "../../../packages/plugin-base/src/client/react.mjs";
import { BUILTIN, createSlots, SlotError } from "../../../packages/plugin-base/src/client/slots.mjs";
import { SLOTS } from "../../../packages/plugin-base/src/protocol.mjs";
import { check } from "../../../packages/plugin-cli/src/index.mjs";
import { createPomodoroSurface } from "../../../plugins/v3/official/pomodoro/src/surface.ts";
import { resolveExternalCollapsedCenter } from "../../../src/desktop/ui/features/plugin-kernel/collapsedCenterResolve.ts";
import { externalSlotProps, hasSlotComponent } from "../../../src/desktop/ui/features/plugin-kernel/externalSlotProps.ts";
import {
  aggregateContributions,
  GLOW_PRIORITY,
  LINE_PRIORITY,
} from "../../../src/desktop/ui/features/plugin-kernel/islandContributions.ts";
import {
  mapSurfaceSnapshot,
  SURFACE_CARD_ACTION_PREFIX,
  SURFACE_CARD_SECONDARY_PREFIX,
  SURFACE_GLOW_COLORS,
  SURFACE_LINE_ACTION,
  SURFACE_LINE_ITEM,
} from "../../../src/desktop/ui/features/plugin-kernel/islandSurfaceBridge.ts";
import {
  DEFAULT_PLUGIN_SURFACE_PREFS_STATE,
  withGlobalSurfaceReveal,
  withPluginSurfacePref,
} from "../../../src/desktop/ui/lib/plugin-surface-prefs/prefs.ts";

const HELLO = fileURLToPath(new URL("../../../packages/plugin-cli/test/fixtures/hello", import.meta.url));
const scratch = mkdtempSync(join(tmpdir(), "fuyu-surface-bridge-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

test("mapSurfaceSnapshot maps line, glow, progress, hoverCard and caps priorities below built-ins", () => {
  const now = 50_000;
  const snapshot = {
    at: now,
    plugins: [
      {
        plugin: "@alice/ci",
        line: { text: "Deploy running", icon: "rocket", command: "open", level: "urgent", priority: 999, updatedAt: now, expiresAt: now + 5_000 },
        glow: { tone: "warning", pulse: true, priority: 999, updatedAt: now, expiresAt: now + 3_000 },
        progress: { value: 0.5, label: "50%", updatedAt: now },
        hoverCard: {
          title: "Deploy #42",
          subtitle: "Staging",
          badge: "CI",
          chips: "ci-chip",
          urgent: true,
          action: { label: "Pause", command: "pause", icon: "pause" },
          secondaryAction: { label: "Stop", command: "stop" },
          updatedAt: now,
        },
        reveal: { reason: "failed", holdMs: 4_000, holdUntil: now + 4_000, requestedAt: now, expiresAt: now + 4_000 },
      },
    ],
  };

  const mappedDefault = mapSurfaceSnapshot(snapshot, DEFAULT_PLUGIN_SURFACE_PREFS_STATE, {
    now,
    pagesByPlugin: new Map([["@alice/ci", "ci-page"]]),
  });
  assert.equal(mappedDefault.activeLine?.text, "Deploy running");
  assert.equal(mappedDefault.activeLine?.priority, 48);
  assert.equal(mappedDefault.actions[SURFACE_LINE_ACTION]?.command, "open");
  assert.equal(mappedDefault.actions[`${SURFACE_CARD_ACTION_PREFIX}@alice/ci`]?.command, "pause");
  assert.equal(mappedDefault.actions[`${SURFACE_CARD_SECONDARY_PREFIX}@alice/ci`]?.command, "stop");

  const combined = aggregateContributions(
    [
      mappedDefault.contributions,
      [
        { kind: "line", item: "agent.interjection", priority: LINE_PRIORITY.agentInterjection },
        { kind: "glow", color: "#30d158", priority: GLOW_PRIORITY.agentDone, reason: "agent-status.done" },
      ],
    ],
    true,
  );
  assert.equal(combined.lines[0].item, "agent.interjection");
  assert.equal(combined.lines[1].item, SURFACE_LINE_ITEM);
  assert.equal(combined.lines[1].priority, 48);
  assert.equal(combined.glow?.reason, "agent-status.done");
  assert.equal(combined.reveal.allowed, false);
  assert.equal(combined.hold, false);
  assert.equal(combined.playback?.durationMs, 10_000_000);
  assert.equal(combined.hoverCards.length, 1);
  assert.equal(combined.hoverCards[0].category, "plugin");
  assert.equal(combined.hoverCards[0].page, "ci-page");

  const onlyPlugin = aggregateContributions([mappedDefault.contributions], true);
  assert.equal(onlyPlugin.glow?.color, SURFACE_GLOW_COLORS.warning);
  assert.equal(onlyPlugin.glow?.priority, 42);
  assert.equal(onlyPlugin.glow?.pulse, true);
});

test("per-plugin surface preferences independently gate surface, glow, and reveal", () => {
  const now = 60_000;
  const snapshot = {
    at: now,
    plugins: [
      {
        plugin: "@alice/ci",
        line: { text: "Live", level: "active", priority: 32, updatedAt: now, expiresAt: null },
        glow: { tone: "accent", pulse: false, priority: 35, updatedAt: now, expiresAt: null },
        progress: { startedAt: now - 1000, durationMs: 10_000, updatedAt: now },
        hoverCard: { title: "Title", subtitle: "Sub", urgent: false, updatedAt: now },
        reveal: { holdMs: 3_000, holdUntil: now + 3_000, requestedAt: now, expiresAt: now + 3_000 },
      },
    ],
  };

  const noSurface = withPluginSurfacePref(DEFAULT_PLUGIN_SURFACE_PREFS_STATE, "@alice/ci", { surface: false });
  const mappedNoSurface = mapSurfaceSnapshot(snapshot, noSurface, { now });
  assert.equal(mappedNoSurface.activeLine, null);
  assert.deepEqual(mappedNoSurface.contributions.map((c) => c.kind), ["glow"]);

  const noGlow = withPluginSurfacePref(DEFAULT_PLUGIN_SURFACE_PREFS_STATE, "@alice/ci", { glow: false });
  const mappedNoGlow = mapSurfaceSnapshot(snapshot, noGlow, { now });
  assert.equal(mappedNoGlow.contributions.some((c) => c.kind === "glow"), false);
  assert.equal(mappedNoGlow.contributions.some((c) => c.kind === "line"), true);

  const allowReveal = withPluginSurfacePref(DEFAULT_PLUGIN_SURFACE_PREFS_STATE, "@alice/ci", { reveal: true });
  const mappedReveal = mapSurfaceSnapshot(snapshot, allowReveal, { now });
  assert.equal(mappedReveal.contributions.some((c) => c.kind === "reveal"), true);
  assert.equal(mappedReveal.contributions.some((c) => c.kind === "hold"), true);

  const globalOff = withGlobalSurfaceReveal(allowReveal, false);
  const mappedGlobalOff = mapSurfaceSnapshot(snapshot, globalOff, { now });
  assert.equal(mappedGlobalOff.contributions.some((c) => c.kind === "reveal"), false);
  assert.equal(mappedGlobalOff.contributions.some((c) => c.kind === "hold"), false);
});

test("island.collapsed-center/v1 stays active for external plugins when center-pattern is disabled", () => {
  const slots = createSlots(SLOTS);
  const View = () => null;
  slots.add("island.collapsed-center/v1", { id: "center-pattern", width: 24, component: View }, "center-pattern", { external: false });
  slots.add(
    "island.collapsed-center/v1",
    { id: "pet", width: ({ size }) => size + 6, shown: ({ paused }) => !paused, component: View },
    "@alice/pet",
    { external: true },
  );

  slots.setDisabledOwners(["center-pattern"]);
  const active = resolveExternalCollapsedCenter(slots.items("island.collapsed-center/v1"), { paused: false, size: 22 });
  assert.ok(active);
  assert.equal(active.entry.id, "pet");
  assert.deepEqual(active.props, { paused: false, size: 22 });
  assert.equal(active.width, 28);

  const hidden = resolveExternalCollapsedCenter(slots.items("island.collapsed-center/v1"), { paused: true, size: 22 });
  assert.equal(hidden, null);
});

test("internal island slots are marked builtinOnly and rejected by slots and fuyu-plugin check", async () => {
  const slots = createSlots(SLOTS);
  const View = () => null;
  for (const name of ["island.alert/v1", "island.notice/v1", "island.line/v1", "island.side/v1"]) {
    assert.equal(SLOTS[name].builtinOnly, true, name);
    slots.add(name, { id: "builtin-ok", component: View }, BUILTIN, { external: false });
    assert.throws(
      () => slots.add(name, { id: "third-party", component: View }, "@alice/x", { external: true }),
      (error) => error instanceof SlotError && error.code === "forbidden" && error.message.includes("island.surface/v1"),
      name,
    );
  }

  const dir = join(scratch, "dead-slot-plugin");
  cpSync(HELLO, dir, { recursive: true });
  const pkgPath = join(dir, "package.json");
  const pkg = JSON.parse(readFileSync(pkgPath, "utf8"));
  pkg.fuyu.slots.push("island.line/v1", "island.alert/v1");
  writeFileSync(pkgPath, `${JSON.stringify(pkg, null, 2)}\n`);
  const report = await check(dir, { allowExperimental: false });
  assert.equal(report.ok, false);
  const builtinErrors = report.errors.filter((item) => item.code === "builtin-only-slot");
  assert.equal(builtinErrors.length, 2);
  assert.ok(builtinErrors.every((item) => item.message.includes("island.surface/v1")));
});

test("externalSlotProps strips internal host/settings/features props while preserving documented props", () => {
  const internalProps = {
    page: "todo",
    quiet: true,
    paused: false,
    size: 22,
    setSettings: () => {},
    host: { secret: true },
    features: { todo: true },
    onOpenSettings: () => {},
    t: { island: {} },
  };
  assert.deepEqual(externalSlotProps("island.collapsed/v1", internalProps), { paused: false });
  const shown = externalSlotProps("island.collapsed/v1", { visible: true, onOpenSettings: () => {} });
  assert.deepEqual(shown, { visible: true });
  assert.equal(externalSlotProps("island.collapsed/v1", { visible: true }), shown, "the same answer does not redraw the item");
  assert.deepEqual(externalSlotProps("island.collapsed/v1", { visible: false }), { visible: false });
  assert.deepEqual(externalSlotProps("island.collapsed/v1", { onOpenSettings: () => {} }), {});
  assert.deepEqual(externalSlotProps("island.header/v1", internalProps), { page: "todo" });
  assert.deepEqual(externalSlotProps("island.collapsed-center/v1", internalProps), { paused: false, size: 22 });
  assert.deepEqual(externalSlotProps("island.runner/v1", internalProps), { quiet: true });
  assert.deepEqual(externalSlotProps("island.page/v1", internalProps), {});

  const slots = createSlots(SLOTS);
  let externalReceived = null;
  let builtinReceived = null;
  slots.add("island.header/v1", { id: "builtin-btn", component: (p) => ((builtinReceived = p), createElement("span")) }, BUILTIN, { external: false });
  slots.add("island.header/v1", { id: "plugin-btn", component: (p) => ((externalReceived = p), createElement("span")) }, "@alice/btn", { external: true });
  renderToStaticMarkup(
    createElement(SlotItems, {
      registry: slots,
      name: "island.header/v1",
      props: internalProps,
      propsFor: (item, p) => (item.external ? externalSlotProps("island.header/v1", p) : p),
    }),
  );
  assert.deepEqual(externalReceived, { page: "todo" });
  assert.equal(builtinReceived.setSettings, internalProps.setSettings);
  assert.equal(hasSlotComponent(undefined), false);
  assert.equal(hasSlotComponent(null), false);
  assert.equal(hasSlotComponent(() => null), true);
});

test("@fuyu/pomodoro surface helper publishes line, progress, hoverCard, completion glow and clears on idle", () => {
  const calls = [];
  const fakeSurface = {
    setLine: async (p) => calls.push(["setLine", p]),
    setGlow: async (p) => calls.push(["setGlow", p]),
    setProgress: async (p) => calls.push(["setProgress", p]),
    setHoverCard: async (p) => calls.push(["setHoverCard", p]),
    clear: async (p) => calls.push(["clear", p]),
  };
  const ctx = { services: { get: () => fakeSurface } };
  const surface = createPomodoroSurface(ctx);

  const at = 1_000_000;
  const baseSettings = {
    focusMinutes: 25,
    shortBreakMinutes: 5,
    longBreakMinutes: 15,
    roundsBeforeLong: 4,
    autoStartBreak: false,
    autoStartFocus: false,
    pauseWhenAway: true,
    sound: false,
    dailyGoal: 4,
    todosExpanded: false,
    showInBar: true,
  };
  surface.sync({
    timer: { id: "t1", kind: "countdown", durationMs: 1_500_000, elapsedMs: 60_000, runningSince: at, alerted: false },
    at,
    phase: "focus",
    activeTodoId: "1",
    activeLabel: "Ship E122.5",
    rounds: 1,
    breakDue: null,
    openTodos: [],
    settings: baseSettings,
    timersHidden: true,
    plannedMs: 1_500_000,
    awayPaused: null,
    awayWatch: true,
  });
  assert.ok(calls.some(([method, p]) => method === "setLine" && p.command === "pause" && p.level === "active"));
  assert.ok(calls.some(([method, p]) => method === "setProgress" && p.durationMs === 1_500_000));
  assert.ok(calls.some(([method, p]) => method === "setHoverCard" && p.title === "Ship E122.5" && p.action.command === "pause" && p.secondaryAction.command === "stop"));

  surface.celebrate("focus");
  assert.ok(calls.some(([method, p]) => method === "setGlow" && p.tone === "success" && p.pulse === true));

  surface.sync({
    timer: null,
    at: at + 5000,
    phase: null,
    activeTodoId: null,
    activeLabel: "",
    rounds: 2,
    breakDue: "short",
    openTodos: [],
    settings: baseSettings,
    timersHidden: true,
    plannedMs: null,
    awayPaused: null,
    awayWatch: true,
  });
  assert.ok(calls.some(([method, p]) => method === "clear" && p.kinds.includes("line") && !p.kinds.includes("glow")));
});
