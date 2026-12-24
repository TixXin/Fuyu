import assert from "node:assert/strict";
import test from "node:test";
import { USAGE_PROVIDERS, usageCardLines } from "../../../src/desktop/ui/features/claude-usage/usageRing.ts";
import { en, zhCN } from "../../../src/desktop/ui/i18n/sections/claudeUsage.ts";
import { groupPeaks, hoverLineText, usageGroups } from "../../../src/desktop/ui/lib/agent-usage/groups.ts";

const MINUTE = 60_000;
const NOW = 1_800_000_000_000;
const agy = USAGE_PROVIDERS.find(({ id }) => id === "antigravity");
const live = {
  source: "antigravityCloud",
  updatedAt: NOW - MINUTE,
  plan: "Pro",
  fiveHour: { name: "gemini5h", used: 7.4, resetsAt: NOW + 294 * MINUTE },
  sevenDay: { name: "gemini7d", used: 74, resetsAt: NOW + 6 * 1440 * MINUTE },
  models: [
    { name: "3p5h", used: 0, resetsAt: null },
    { name: "3p7d", used: 85, resetsAt: NOW + 3 * 1440 * MINUTE },
  ],
};
const rows = (lines) => lines.map((line) => (line.heading ? `# ${line.text}` : hoverLineText(line)));

test("the Antigravity card lists its two model groups, the week first, like agy does", () => {
  assert.deepEqual(rows(usageCardLines(live, NOW, zhCN, false, agy)), [
    "Antigravity · Pro",
    "# Gemini",
    "7 天 · 6 天 0 小时后重置 74%",
    "5 小时 · 4 小时 54 分后重置 7%",
    "# Claude / GPT",
    "7 天 · 3 天 0 小时后重置 85%",
    "5 小时 0%",
    "1 分钟前更新 · 来自 Antigravity 云端",
  ]);
  assert.deepEqual(rows(usageCardLines({ ...live, fiveHour: null, sevenDay: null }, NOW, en, true, agy)).slice(1, 4), [
    "# Claude / GPT",
    "7d · resets in 3d 0h 15% left",
    "5h 100% left",
  ]);
});

test("each group is summed up by its fullest window, and other agents stay ungrouped", () => {
  assert.deepEqual(groupPeaks(live).map((window) => window.name), ["gemini7d", "3p7d"]);
  assert.deepEqual(usageGroups({ ...live, models: [{ name: "Fable", used: 1, resetsAt: null }] }), []);
  assert.deepEqual(usageGroups({ ...live, fiveHour: null, sevenDay: null, models: [] }), []);
});
