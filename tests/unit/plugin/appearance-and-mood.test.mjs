import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { check } from "../../../packages/plugin-cli/src/index.mjs";
import { review } from "../../../packages/plugin-review/src/index.mjs";
import {
  DEFAULT_APPEARANCE,
  MAX_PLUGIN_MOOD_PRIORITY,
  SOURCE_SYMBOL,
  collectPluginThemes,
  parseMoodSubmission,
  reportedAppearance,
} from "../../../src/desktop/ui/features/theme-market/host/appearance.mjs";
import {
  MOOD_PRIORITY,
  agentMoodSignal,
  arbitrateMood,
  normalizeExtendedMood,
  toCenterMood,
} from "../../../src/desktop/ui/features/center-pattern/moodBus.ts";
import { centerMoodFor } from "../../../src/desktop/ui/features/center-pattern/centerSettings.ts";

test("appearance/v1 reports extended read-only theme fields and aggregates plugin themes", () => {
  const next = reportedAppearance(
    DEFAULT_APPEARANCE,
    {
      jellyfishStyle: "neon",
      themeMode: "system",
      resolvedTheme: "light",
      accentColor: "#38bdf8",
      appearanceMode: "liquidGlass",
      islandForm: "notch",
    },
    { window: "island" },
    100,
  );
  assert.deepEqual(next, {
    jellyfishStyle: "neon",
    themeMode: "system",
    resolvedTheme: "light",
    accentColor: "#38bdf8",
    appearanceMode: "liquidGlass",
    islandForm: "notch",
    at: 100,
  });
  assert.equal(
    reportedAppearance(
      next,
      {
        jellyfishStyle: "neon",
        themeMode: "system",
        resolvedTheme: "light",
        accentColor: "#38bdf8",
        appearanceMode: "liquidGlass",
        islandForm: "notch",
      },
      { window: "island" },
      200,
    ),
    next,
  );

  const themes = collectPluginThemes([
    {
      options: {
        id: "@acme/neon",
        disabled: false,
        [SOURCE_SYMBOL]: {
          package: "@acme/neon",
          declared: {
            themes: [{ id: "cyber", name: { "zh-CN": "赛博", en: "Cyber" }, file: "themes/cyber.json" }],
          },
        },
      },
    },
    {
      options: {
        id: "@acme/disabled",
        disabled: true,
        [SOURCE_SYMBOL]: {
          package: "@acme/disabled",
          declared: {
            themes: [{ id: "off", name: "Off", file: "themes/off.json" }],
          },
        },
      },
    },
  ]);
  assert.ok(themes.some((t) => t.builtin && t.id === "fuyu.dark"));
  assert.ok(themes.some((t) => !t.builtin && t.id === "@acme/neon:cyber" && t.plugin === "@acme/neon"));
  assert.ok(!themes.some((t) => t.plugin === "@acme/disabled"));
});

test("appearance/v1 mood submission caps third-party priority and maps unknown moods to idle", () => {
  const entry = parseMoodSubmission(
    { mood: "focus", priority: 999, expiresInMs: 5000 },
    { plugin: "@alice/pomodoro" },
    1000,
  );
  assert.equal(entry.plugin, "@alice/pomodoro");
  assert.equal(entry.mood, "focus");
  assert.equal(entry.priority, MAX_PLUGIN_MOOD_PRIORITY);
  assert.equal(entry.expiresAt, 6000);

  const fallback = parseMoodSubmission({ mood: "rainbow-unicorn" }, { plugin: "@alice/pomodoro" }, 1000);
  assert.equal(fallback.mood, "idle");
});

test("moodBus strictly arbitrates priorities and preserves legacy agent mood parity", () => {
  const noon = new Date(2026, 5, 1, 12, 0, 0).getTime();
  const night = new Date(2026, 5, 1, 2, 0, 0).getTime();

  assert.equal(normalizeExtendedMood("playing"), "playing");
  assert.equal(normalizeExtendedMood("unknown-mood"), "idle");
  assert.equal(toCenterMood("playing"), "running");
  assert.equal(toCenterMood("focus"), "running");
  assert.equal(toCenterMood("sleep"), "sleep");

  const agentWaiting = agentMoodSignal([{ phase: "waiting", updatedAt: noon }], noon);
  const agentFailed = agentMoodSignal([{ phase: "failed", updatedAt: noon }], noon);
  const focus = { id: "builtin:timer", source: "timer", kind: "focus", mood: "focus", priority: MOOD_PRIORITY.focus, updatedAt: noon };
  const music = { id: "builtin:music", source: "music", kind: "music", mood: "playing", priority: MOOD_PRIORITY.music, updatedAt: noon };
  const plugin = { id: "plugin:@a/b", source: "@a/b", kind: "plugin", mood: "done", priority: 999, updatedAt: noon + 10 };

  assert.equal(arbitrateMood([plugin, music, focus, agentFailed, agentWaiting], { now: noon, doze: true }), "waiting");
  assert.equal(arbitrateMood([plugin, music, focus, agentFailed], { now: noon, doze: true }), "failed");
  assert.equal(arbitrateMood([plugin, music, focus], { now: noon, doze: true }), "focus");
  assert.equal(arbitrateMood([plugin, music], { now: noon, doze: true }), "playing");
  assert.equal(arbitrateMood([plugin], { now: night, doze: true }), "done");
  assert.equal(arbitrateMood([], { now: night, doze: true }), "sleep");
  assert.equal(arbitrateMood([], { now: noon, doze: true }), "idle");

  const expired = { id: "plugin:@a/old", source: "@a/old", kind: "plugin", mood: "done", updatedAt: noon - 5000, expiresAt: noon - 1 };
  assert.equal(arbitrateMood([expired], { now: noon, doze: false }), "idle");

  const samples = [
    [],
    [{ phase: "running", updatedAt: noon }],
    [{ phase: "waiting", updatedAt: noon }, { phase: "running", updatedAt: noon }],
    [{ phase: "failed", updatedAt: noon }, { phase: "stale", updatedAt: noon }],
    [{ phase: "completed", updatedAt: noon - 500 }],
    [{ phase: "running", updatedAt: noon, compacting: true }],
  ];
  for (const agents of samples) {
    for (const doze of [false, true]) {
      const expected = centerMoodFor(agents, night, doze);
      const sig = agentMoodSignal(agents, night);
      const actual = toCenterMood(arbitrateMood(sig ? [sig] : [], { now: night, doze }));
      assert.equal(actual, expected);
    }
  }
});

test("zero-code declarative asset plugin passes plugin-cli check and gets green tier in plugin-review", async () => {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-pure-asset-"));
  try {
    mkdirSync(join(dir, "assets"), { recursive: true });
    mkdirSync(join(dir, "themes"), { recursive: true });
    mkdirSync(join(dir, "mascots"), { recursive: true });
    mkdirSync(join(dir, "sounds"), { recursive: true });
    writeFileSync(join(dir, "assets", "icon.svg"), '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><circle cx="8" cy="8" r="6"/></svg>');
    writeFileSync(join(dir, "themes", "cyber.json"), JSON.stringify({ app: "fuyu", kind: "theme", version: 1, name: "Cyber", appearance: { islandBackgroundColor: "#0f172a" } }));
    writeFileSync(join(dir, "mascots", "spark.svg"), '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M8 1l2 5h5l-4 3 1 5-4-3-4 3 1-5-4-3h5z"/></svg>');
    writeFileSync(join(dir, "sounds", "ping.wav"), Buffer.from("RIFF0000WAVEfmt "));
    writeFileSync(
      join(dir, "package.json"),
      JSON.stringify(
        {
          name: "@acme/fuyu-neon-pack",
          version: "1.0.0",
          type: "module",
          license: "MIT",
          repository: "github:acme/fuyu-neon-pack",
          engines: { fuyu: ">=0.3.17-beta.6" },
          fuyu: {
            manifest: 1,
            displayName: { "zh-CN": "霓虹套件", en: "Neon Pack" },
            description: { "zh-CN": "零代码主题与音效", en: "Zero-code theme and sound pack" },
            icon: "assets/icon.svg",
            categories: ["utilities"],
            themes: [{ id: "cyber", name: { "zh-CN": "赛博", en: "Cyber" }, file: "themes/cyber.json" }],
            mascots: [{ id: "spark", name: "Spark", kind: "vector", file: "mascots/spark.svg" }],
            soundPacks: [{ id: "click", name: "Click", dir: "sounds", events: { notify: "ping.wav" } }],
          },
        },
        null,
        2,
      ),
    );

    const checkResult = await check(dir);
    assert.equal(checkResult.ok, true, JSON.stringify(checkResult.errors));

    const reviewReport = review({ newDir: dir });
    assert.equal(reviewReport.tier, "green", JSON.stringify(reviewReport.findings));

    writeFileSync(join(dir, "mascots", "spark.svg"), '<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>');
    const unsafeCheck = await check(dir);
    assert.equal(unsafeCheck.ok, false);
    assert.ok(unsafeCheck.errors.some((issue) => issue.code === "asset-content"));
    const unsafeReview = review({ newDir: dir });
    assert.equal(unsafeReview.tier, "red");
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
