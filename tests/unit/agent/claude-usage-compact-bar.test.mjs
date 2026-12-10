import assert from "node:assert/strict";
import test from "node:test";
import { USAGE_STALE_MS } from "../../../src/desktop/ui/lib/agent-usage/usage.ts";
import {
  compactBarProviders,
  normalizeCollapsedUsageBarMode,
  normalizeCollapsedUsageBarThreshold,
  pickCompactUsageBar,
  tightestUsageWindow,
} from "../../../src/desktop/ui/features/claude-usage/compactBar.ts";
import { USAGE_COLORS, USAGE_PROVIDERS } from "../../../src/desktop/ui/features/claude-usage/usageRing.ts";

const NOW = Date.parse("2026-12-07T08:00:00Z");
const MINUTE = 60_000;

function sampleUsage(overrides = {}) {
  return {
    updatedAt: NOW - MINUTE,
    fiveHour: { name: "", used: 42, resetsAt: NOW + 120 * MINUTE },
    sevenDay: { name: "", used: 17, resetsAt: NOW + 3 * 1440 * MINUTE },
    models: [],
    plan: "Pro",
    ...overrides,
  };
}

const provider = (id) => USAGE_PROVIDERS.find((item) => item.id === id);

test("compact usage bar mode and threshold normalize invalid inputs safely", () => {
  assert.equal(normalizeCollapsedUsageBarMode(undefined), "off");
  assert.equal(normalizeCollapsedUsageBarMode("high"), "high");
  assert.equal(normalizeCollapsedUsageBarMode("always"), "always");
  assert.equal(normalizeCollapsedUsageBarMode("bogus"), "off");

  assert.equal(normalizeCollapsedUsageBarThreshold(undefined), 75);
  assert.equal(normalizeCollapsedUsageBarThreshold(60), 60);
  assert.equal(normalizeCollapsedUsageBarThreshold(80), 80);
  assert.equal(normalizeCollapsedUsageBarThreshold(42), 75);
  assert.equal(normalizeCollapsedUsageBarThreshold(Number.NaN), 75);
});

test("compact usage bar respects off/high/always modes, high-water threshold, staleness, and warning colors", () => {
  const claude = provider("claudeCode");
  const codex = provider("codex");
  const lowEntry = { provider: claude, usage: sampleUsage({ fiveHour: { name: "", used: 74, resetsAt: NOW + 60 * MINUTE } }) };
  const atLineEntry = { provider: claude, usage: sampleUsage({ fiveHour: { name: "", used: 75, resetsAt: NOW + 60 * MINUTE } }) };
  const dangerCodex = { provider: codex, usage: sampleUsage({ fiveHour: { name: "", used: 92, resetsAt: NOW + 30 * MINUTE } }) };
  const staleHigh = { provider: claude, usage: sampleUsage({ updatedAt: NOW - USAGE_STALE_MS - 1, fiveHour: { name: "", used: 96, resetsAt: null } }) };

  assert.equal(pickCompactUsageBar([atLineEntry], NOW, { mode: "off", threshold: 75 }), null);
  assert.equal(pickCompactUsageBar([lowEntry], NOW, { mode: "high", threshold: 75 }), null);
  assert.equal(pickCompactUsageBar([staleHigh], NOW, { mode: "high", threshold: 75 }), null);
  assert.equal(pickCompactUsageBar([{ provider: claude, usage: null }], NOW, { mode: "always" }), null);

  const atThreshold = pickCompactUsageBar([atLineEntry], NOW, { mode: "high", threshold: 75 });
  assert.equal(atThreshold?.provider.id, "claudeCode");
  assert.equal(atThreshold?.displayPercent, 75);
  assert.equal(atThreshold?.level, "warn");
  assert.equal(atThreshold?.color, USAGE_COLORS.warn);

  const highest = pickCompactUsageBar([atLineEntry, dangerCodex], NOW, { mode: "high", threshold: 75 });
  assert.equal(highest?.provider.id, "codex");
  assert.equal(highest?.displayPercent, 92);
  assert.equal(highest?.level, "danger");
  assert.equal(highest?.color, USAGE_COLORS.danger);

  const alwaysNormal = pickCompactUsageBar([{ provider: claude, usage: sampleUsage() }], NOW, { mode: "always" });
  assert.equal(alwaysNormal?.displayPercent, 42);
  assert.equal(alwaysNormal?.level, "normal");
  assert.equal(alwaysNormal?.color, claude.color);

  const remainingDanger = pickCompactUsageBar([dangerCodex], NOW, { mode: "always", remaining: true });
  assert.equal(remainingDanger?.displayPercent, 8);
  assert.ok(Math.abs((remainingDanger?.fillRatio ?? 0) - 0.08) < 1e-9);
  assert.equal(remainingDanger?.level, "danger");
  assert.equal(remainingDanger?.color, USAGE_COLORS.danger);

  const preferFresh = pickCompactUsageBar([staleHigh, lowEntry], NOW, { mode: "always" });
  assert.equal(preferFresh?.stale, false);
  assert.equal(preferFresh?.displayPercent, 74);

  const staleOnly = pickCompactUsageBar([staleHigh], NOW, { mode: "always" });
  assert.equal(staleOnly?.stale, true);
  assert.equal(staleOnly?.level, "stale");
  assert.equal(staleOnly?.color, USAGE_COLORS.stale);

  assert.deepEqual(compactBarProviders([]).map(({ id }) => id), ["claudeCode", "codex"]);
  assert.deepEqual(compactBarProviders([codex]).map(({ id }) => id), ["codex"]);
});

test("tightestUsageWindow prefers primary token quotas over auxiliary MCP limits", () => {
  const glm = sampleUsage({
    fiveHour: { name: "", used: 27, resetsAt: NOW + 60 * MINUTE },
    sevenDay: null,
    models: [{ name: "mcpMonth", used: 75, resetsAt: NOW + 10 * 1440 * MINUTE }],
  });
  assert.equal(tightestUsageWindow(glm)?.key, "fiveHour");
  assert.equal(tightestUsageWindow(glm)?.window.used, 27);

  const modelsOnly = sampleUsage({
    fiveHour: null,
    sevenDay: null,
    models: [{ name: "mcpMonth", used: 75, resetsAt: null }],
  });
  assert.equal(tightestUsageWindow(modelsOnly)?.key, "mcpMonth");
  assert.equal(tightestUsageWindow(modelsOnly)?.window.used, 75);
});
