import assert from "node:assert/strict";
import test from "node:test";
import {
  avatarPaletteIndex,
  AVATAR_PALETTE_COUNT,
  feedbackBreakdown,
  nameInitials,
  normalizeContributorsDataset,
} from "../../../src/desktop/ui/features/updater/contributors/contributorsData.ts";
import { buildIsleLayout } from "../../../src/desktop/ui/features/updater/contributors/isleLayout.ts";
import {
  CONTRIBUTORS_VIEW_STORAGE_KEY,
  cycleContributorsView,
  DEFAULT_CONTRIBUTORS_VIEW,
  loadContributorsView,
  normalizeContributorsView,
  saveContributorsView,
} from "../../../src/desktop/ui/features/updater/contributors/storage.ts";
import "./settingsCategorySlot.mjs";
import { searchCategories } from "../../../src/desktop/ui/windows/settings/categories.ts";
import { en as enCategories, zhCN as zhCategories } from "../../../src/desktop/ui/i18n/sections/settings/categories.ts";

function withMockStorage(run) {
  const store = new Map();
  const prevWindow = globalThis.window;
  globalThis.window = {
    localStorage: {
      getItem: (key) => (store.has(key) ? store.get(key) : null),
      setItem: (key, value) => { store.set(key, String(value)); },
      removeItem: (key) => { store.delete(key); },
    },
  };
  try {
    return run(store);
  } finally {
    if (prevWindow === undefined) delete globalThis.window;
    else globalThis.window = prevWindow;
  }
}

test("normalizeContributorsDataset rejects invalid inputs, deduplicates accounts, strips unsafe avatars and preserves valid records", () => {
  const empty = normalizeContributorsDataset(null);
  assert.deepEqual(empty.codeContributors, []);
  assert.deepEqual(empty.reporters, []);
  assert.deepEqual(empty.groupMembers, []);

  const parsed = normalizeContributorsDataset({
    version: 1,
    generatedAt: "2026-12-21",
    stats: { stars: 602, forks: 12, officialPlugins: 28, totalCommits: 9427, totalIssues: 120 },
    codeContributors: [
      { id: "flyl1u", login: "flyl1u", tier: "origin", commits: 142, issues: 0, firstDate: "2026-07-04", avatar: "gh-flyl1u.png", types: ["code", "invalid"] },
      { id: "dup", login: "FLYL1U", tier: "code", commits: 1, avatar: "../bad.png" },
      { id: "TixXin", login: "TixXin", tier: "maintainer", commits: 9017, avatar: "gh-TixXin.png", summary: { "zh-CN": "主创", en: "Creator" }, types: [] },
      { login: "" },
    ],
    reporters: [
      { login: "flyl1u", issues: 5 },
      { login: "QinqianFR", issues: 11, firstDate: "2026-11-05", avatar: "gh-QinqianFR.png" },
      { login: "bad-avatar", issues: 0, avatar: "https://evil.example/a.png" },
    ],
    groupMembers: [
      { id: "g-1", name: "小王", feedback: 5, firstDate: "2026-11-02", avatar: "wx-g-1.jpg" },
      { id: "g-1", name: "重复", feedback: 2 },
      { id: "g-2", name: "小红", feedback: 0, avatar: "../escape.jpg" },
      { id: "", name: "缺id" },
    ],
    bots: [
      { id: "b1", name: "Bot", role: { "zh-CN": "助手", en: "Bot" }, desc: { "zh-CN": "说明", en: "Desc" }, url: "https://github.com/TixXin/fuyu" },
      { id: "b2", name: "Unsafe", role: { "zh-CN": "坏", en: "Bad" }, desc: { "zh-CN": "坏", en: "Bad" }, url: "javascript:alert(1)" },
    ],
    community: { "zh-CN": "感谢群友", en: "Thanks everyone" },
  });

  assert.deepEqual(parsed.codeContributors.map((item) => item.login), ["flyl1u", "TixXin"]);
  assert.deepEqual(parsed.codeContributors[0].types, ["code"]);
  assert.deepEqual(parsed.codeContributors[1].types, ["code"]);
  assert.deepEqual(parsed.reporters.map((item) => item.login), ["QinqianFR", "bad-avatar"]);
  assert.equal(parsed.reporters[1].issues, 1);
  assert.equal(parsed.reporters[1].avatar, null);
  assert.deepEqual(parsed.groupMembers.map((item) => [item.id, item.feedback, item.avatar]), [
    ["g-1", 5, "wx-g-1.jpg"],
    ["g-2", 1, null],
  ]);
  assert.equal(parsed.bots.length, 1);
});

test("buildIsleLayout places origin, maintainer, reporters and group members deterministically without overlaps", () => {
  const dataset = normalizeContributorsDataset({
    version: 1,
    generatedAt: "2026-12-21",
    codeContributors: [
      { login: "flyl1u", tier: "origin", commits: 142, avatar: "gh-flyl1u.png" },
      { login: "TixXin", tier: "maintainer", commits: 9017, avatar: "gh-TixXin.png" },
      { login: "ShengLin1001", tier: "core", commits: 237, issues: 79, avatar: "gh-ShengLin1001.png" },
      { login: "dev-a", tier: "code", commits: 10 },
      { login: "dev-b", tier: "code", commits: 3 },
    ],
    reporters: Array.from({ length: 24 }, (_, idx) => ({
      login: `reporter-${idx + 1}`,
      issues: idx < 4 ? 5 - idx : 1,
    })),
    groupMembers: Array.from({ length: 35 }, (_, idx) => ({
      id: `g-${idx + 1}`,
      name: `群友${idx + 1}`,
      feedback: idx < 5 ? 4 : 1,
    })),
  });

  for (const narrow of [false, true]) {
    const first = buildIsleLayout(dataset, narrow);
    const second = buildIsleLayout(dataset, narrow);
    assert.deepEqual(first, second, `layout must be deterministic (narrow=${narrow})`);
    assert.equal(first.nodes.length, 5 + 24 + 35);
    assert.ok(first.originPos && first.maintainerPos);
    assert.ok(first.originPos.xPct < 50 && first.maintainerPos.xPct > 50);

    for (let i = 0; i < first.nodes.length; i += 1) {
      const a = first.nodes[i];
      assert.ok(a.xPx - a.halfW >= 0 && a.xPx + a.halfW <= first.widthPx, `node ${a.id} stays within width`);
      assert.ok(a.yPx - a.halfH >= 0 && a.yPx + a.halfH <= first.heightPx, `node ${a.id} stays within height`);
      if (a.kind === "group") assert.equal(a.githubUrl, null);
      else assert.ok(a.githubUrl?.startsWith("https://github.com/"));
      for (let j = i + 1; j < first.nodes.length; j += 1) {
        const b = first.nodes[j];
        const overlapX = Math.abs(a.xPx - b.xPx) < a.halfW + b.halfW;
        const overlapY = Math.abs(a.yPx - b.yPx) < a.halfH + b.halfH;
        assert.ok(!(overlapX && overlapY), `nodes ${a.id} and ${b.id} must not overlap (narrow=${narrow})`);
      }
    }
  }
});

test("nameInitials and avatarPaletteIndex handle Latin, Chinese and empty names deterministically", () => {
  assert.equal(nameInitials("TixXin"), "TX");
  assert.equal(nameInitials("flyl1u"), "FL");
  assert.equal(nameInitials("浮屿群友"), "浮屿");
  assert.equal(nameInitials("   "), "?");
  const index = avatarPaletteIndex("TixXin");
  assert.ok(index >= 0 && index < AVATAR_PALETTE_COUNT);
  assert.equal(avatarPaletteIndex("TixXin"), index);
});

test("contributors view storage normalizes invalid values, persists selection and cycles views", () => {
  assert.equal(normalizeContributorsView("credits"), "credits");
  assert.equal(normalizeContributorsView("unknown"), DEFAULT_CONTRIBUTORS_VIEW);
  assert.equal(normalizeContributorsView(null), DEFAULT_CONTRIBUTORS_VIEW);

  assert.equal(cycleContributorsView("isles", 1), "credits");
  assert.equal(cycleContributorsView("wall", 1), "isles");
  assert.equal(cycleContributorsView("isles", -1), "wall");

  withMockStorage((store) => {
    assert.equal(loadContributorsView(), DEFAULT_CONTRIBUTORS_VIEW);
    store.set(CONTRIBUTORS_VIEW_STORAGE_KEY, "corrupted-value");
    assert.equal(loadContributorsView(), DEFAULT_CONTRIBUTORS_VIEW);
    assert.equal(saveContributorsView("tideline"), true);
    assert.equal(store.get(CONTRIBUTORS_VIEW_STORAGE_KEY), "tideline");
    assert.equal(loadContributorsView(), "tideline");
  });
});

test("settings search finds aboutContributors in Chinese and English", () => {
  const describe = (page) => [
    zhCategories[page] ?? "",
    zhCategories.keywords[page] ?? "",
    enCategories[page] ?? "",
    enCategories.keywords[page] ?? "",
  ].join(" ");
  for (const query of ["贡献者", "致谢", "鸣谢", "contributors", "credits"]) {
    assert.ok(searchCategories(query, describe).includes("aboutContributors"), `expected query "${query}" to find aboutContributors`);
  }
});

test("feedbackBreakdown sums non-maintainer issues and group member feedback", () => {
  const dataset = normalizeContributorsDataset({
    version: 1,
    generatedAt: "2026-12-21",
    stats: { stars: 600, forks: 12, officialPlugins: 28, totalCommits: 9400, totalIssues: 120 },
    codeContributors: [{ login: "ShengLin1001", tier: "core", commits: 237, issues: 79 }],
    reporters: [{ login: "alice", issues: 41 }],
    groupMembers: [
      { id: "g-1", name: "甲", feedback: 12 },
      { id: "g-2", name: "乙", feedback: 8 },
    ],
  });
  assert.deepEqual(feedbackBreakdown(dataset), {
    communityIssues: 120,
    groupFeedback: 20,
    total: 140,
  });
});
