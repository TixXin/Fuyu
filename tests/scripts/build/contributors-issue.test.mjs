import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import {
  BANNER_MAX_BYTES,
  generateContributorBanners,
  SYSTEM_FONT_STACK,
} from "../../../scripts/build/contributorsBanner.mjs";
import {
  chunkMentions,
  diffShowcaseSections,
  formatShowcaseMarker,
  MAX_MENTIONS_PER_COMMENT,
  parseShowcaseMarker,
  renderShowcaseBody,
  renderWelcomeComment,
  selectNewMentions,
  selectRecentNewcomers,
  SHOWCASE_BODY_VERSION,
} from "../../../scripts/build/contributorsIssueRender.mjs";
import { parseIssueArgs, runContributorsIssue } from "../../../scripts/build/contributorsIssue.mjs";

function sampleDataset() {
  return {
    version: 1,
    generatedAt: "2026-12-21",
    stats: { stars: 602, forks: 12, officialPlugins: 28, totalCommits: 500, totalIssues: 14 },
    codeContributors: [
      {
        id: "flyl1u",
        login: "flyl1u",
        tier: "origin",
        commits: 40,
        issues: 0,
        firstDate: "2026-07-04",
        avatar: "gh-flyl1u.png",
        role: { "zh-CN": "起源", en: "Origin" },
        summary: { "zh-CN": "上游项目作者", en: "Upstream creator" },
      },
      {
        id: "TixXin",
        login: "TixXin",
        tier: "maintainer",
        commits: 400,
        issues: 0,
        firstDate: "2026-11-03",
        avatar: "gh-TixXin.png",
        role: { "zh-CN": "主创 / 维护者", en: "Creator & Maintainer" },
        summary: { "zh-CN": "浮屿主创", en: "Fuyu maintainer" },
      },
      {
        id: "ShengLin1001",
        login: "ShengLin1001",
        tier: "core",
        commits: 50,
        issues: 8,
        firstDate: "2026-11-06",
        avatar: "gh-ShengLin1001.png",
        role: { "zh-CN": "核心协作者", en: "Core Collaborator" },
        summary: { "zh-CN": "核心功能开发", en: "Core features" },
      },
      {
        id: "devA",
        login: "devA",
        tier: "code",
        commits: 10,
        issues: 0,
        firstDate: "2026-12-10",
        avatar: "gh-devA.png",
        summary: { "zh-CN": "快捷键修复", en: "Shortcut fix" },
      },
    ],
    reporters: [
      { id: "repA", login: "repA", issues: 4, firstDate: "2026-12-18", avatar: "gh-repA.png" },
      { id: "repOld", login: "repOld", issues: 2, firstDate: "2026-10-01", avatar: "gh-repOld.png" },
    ],
    groupMembers: [
      {
        id: "g-secret001",
        name: "小岛群友",
        wxid: "wxid_never_leak_this",
        wechatId: "secret_wechat_123",
        feedback: 9,
        firstDate: "2026-12-15",
        avatar: "wx-g-secret001.jpg",
      },
    ],
    milestones: [
      {
        id: "origin",
        date: "2026-07-04",
        title: { "zh-CN": "第一行代码", en: "First Commit" },
        desc: { "zh-CN": "一切开始", en: "Where it began" },
        peopleIds: ["flyl1u"],
      },
    ],
    bots: [{ id: "fuxi-autopilot", name: "Fuxi Autopilot" }],
    community: { "zh-CN": "感谢群里伙伴", en: "Thanks community" },
  };
}

test("renderShowcaseBody renders all sections with links instead of @-mentions, omits WeChat IDs, and includes marker", () => {
  const dataset = sampleDataset();
  const pluginContributors = [
    { login: "pdone", contributions: 3, type: "User", repo: "TixXin/fuyu-plugins" },
    { login: "dependabot[bot]", contributions: 5, type: "Bot", repo: "TixXin/fuyu-plugins" },
  ];
  const body = renderShowcaseBody({
    dataset,
    pluginContributors,
    notes: { excluded: [], noMention: [] },
    markerState: { mentioned: ["devA", "flyl1u"], bodyVersion: SHOWCASE_BODY_VERSION },
    bannerHash: "abc1234567",
    referenceDate: "2026-12-21",
  });

  assert.match(body, /<picture>/);
  assert.match(body, /prefers-color-scheme: dark/);
  assert.match(body, /prefers-color-scheme: light/);
  assert.match(body, /isles-dark\.svg\?v=abc1234567/);
  assert.match(body, /isles-light\.svg\?v=abc1234567/);

  assert.match(body, /## 🌟 起源与主创 \/ Origin & Maintainers/);
  assert.match(body, /## 💻 代码贡献者 \/ Code Contributors \(4\)/);
  assert.match(body, /## 🧭 反馈与测试 \/ Feedback & Testing \(2\)/);
  assert.match(body, /## 💬 微信群伙伴 \/ WeChat Community \(1\)/);
  assert.match(body, /## 🧩 插件作者 \/ Plugin Authors \(1\)/);
  assert.match(body, /## ✨ 新面孔 \/ New Faces/);
  assert.match(body, /## 🗓️ 时间线 \/ Timeline/);
  assert.match(body, /<details>/);
  assert.match(body, /## 🤝 怎样上榜 \/ 不想上榜/);
  assert.match(body, /每天自动更新/);

  assert.match(body, /<a href="https:\/\/github\.com\/devA"><strong>devA<\/strong><\/a>/);
  assert.match(body, /<a href="https:\/\/github\.com\/repA"><strong>repA<\/strong><\/a>/);
  assert.match(body, /<a href="https:\/\/github\.com\/pdone"><strong>pdone<\/strong><\/a>/);

  for (const login of ["flyl1u", "TixXin", "ShengLin1001", "devA", "repA", "repOld", "pdone"]) {
    assert.equal(body.includes(`@${login}`), false, `body must not contain @${login}`);
  }
  assert.equal(body.includes("wxid_never_leak_this"), false);
  assert.equal(body.includes("secret_wechat_123"), false);
  assert.equal(body.includes("dependabot[bot]"), false);

  assert.match(body, /小岛群友/);
  assert.match(body, /9 条反馈/);

  const parsedMarker = parseShowcaseMarker(body);
  assert.equal(parsedMarker.found, true);
  assert.equal(parsedMarker.bodyVersion, SHOWCASE_BODY_VERSION);
  assert.deepEqual(parsedMarker.mentioned, ["devA", "flyl1u"]);

  const withoutPlugins = renderShowcaseBody({
    dataset,
    pluginContributors: [],
    notes: { excluded: [], noMention: [] },
    referenceDate: "2026-12-21",
  });
  assert.equal(withoutPlugins.includes("## 🧩 插件作者"), false);

  const recent = selectRecentNewcomers(dataset, { referenceDate: "2026-12-21", days: 30 });
  assert.deepEqual(recent.map((r) => r.name), ["repA", "小岛群友", "devA"]);
});

test("parseShowcaseMarker and formatShowcaseMarker round-trip, deduplicate, and handle missing or invalid input", () => {
  const missing = parseShowcaseMarker("plain body without marker");
  assert.deepEqual(missing, { found: false, version: 1, mentioned: [], bodyVersion: 0 });

  const broken = parseShowcaseMarker("<!-- fuyu-contributors:v1 {not-json} -->");
  assert.equal(broken.found, false);
  assert.deepEqual(broken.mentioned, []);

  const marker = formatShowcaseMarker({ mentioned: ["bob", "Alice", "alice", "  "], bodyVersion: 2 });
  assert.match(marker, /^<!-- fuyu-contributors:v1 \{.*\} -->$/);
  const decoded = parseShowcaseMarker(`hello\n\n${marker}\n`);
  assert.equal(decoded.found, true);
  assert.equal(decoded.bodyVersion, 2);
  assert.deepEqual(decoded.mentioned, ["Alice", "bob"]);
});

test("selectNewMentions merges sources and excludes maintainers, bots, excluded, noMention, and already mentioned users", () => {
  const dataset = sampleDataset();
  dataset.reporters.push(
    { id: "excludedUser", login: "excludedUser", issues: 2, firstDate: "2026-12-19", avatar: null },
    { id: "quietUser", login: "quietUser", issues: 3, firstDate: "2026-12-19", avatar: null },
    { id: "github-actions[bot]", login: "github-actions[bot]", issues: 1, firstDate: "2026-12-19", avatar: null },
    { id: "fuxi-autopilot", login: "fuxi-autopilot", issues: 1, firstDate: "2026-12-19", avatar: null },
  );
  const pluginContributors = [
    { login: "TixXin", contributions: 20, type: "User", repo: "TixXin/fuyu-plugins" },
    { login: "devA", contributions: 4, type: "User", repo: "TixXin/fuyu-plugins" },
    { login: "pdone", contributions: 2, type: "User", repo: "TixXin/fuyu-plugins" },
    { login: "dependabot[bot]", contributions: 8, type: "Bot", repo: "TixXin/fuyu-plugins" },
  ];

  const { newcomers, skipped } = selectNewMentions({
    dataset,
    pluginContributors,
    notes: {
      excluded: ["EXCLUDEDUSER"],
      noMention: ["QuietUser"],
      bots: [{ id: "fuxi-autopilot" }],
    },
    mentionedLogins: ["flyl1u", "REPOld"],
  });

  const logins = newcomers.map((u) => u.login);
  assert.deepEqual(logins, ["ShengLin1001", "devA", "pdone", "repA"]);
  const mergedDevA = newcomers.find((u) => u.login === "devA");
  assert.equal(mergedDevA.commits, 10);
  assert.equal(mergedDevA.pluginContributions, 4);

  assert.deepEqual(skipped.maintainer, ["TixXin"]);
  assert.ok(skipped.bot.includes("github-actions[bot]"));
  assert.ok(skipped.bot.includes("fuxi-autopilot"));
  assert.deepEqual(skipped.excluded, ["excludedUser"]);
  assert.deepEqual(skipped.noMention, ["quietUser"]);
  assert.deepEqual(skipped.alreadyMentioned.sort(), ["flyl1u", "repOld"]);
});

test("chunkMentions splits into batches of at most 10 and renderWelcomeComment formats @-mentions", () => {
  assert.deepEqual(chunkMentions([]), []);
  assert.equal(chunkMentions([{ login: "u1" }]).length, 1);

  const ten = Array.from({ length: 10 }, (_, i) => ({ login: `u${i + 1}`, commits: 1, issues: 0, pluginContributions: 0 }));
  assert.equal(chunkMentions(ten).length, 1);

  const eleven = [...ten, { login: "u11", commits: 0, issues: 2, pluginContributions: 0 }];
  const twoBatches = chunkMentions(eleven);
  assert.deepEqual(twoBatches.map((b) => b.length), [10, 1]);

  const twentyFive = Array.from({ length: 25 }, (_, i) => ({
    login: `user${i + 1}`,
    commits: i < 5 ? 2 : 0,
    issues: i >= 5 ? 1 : 0,
    pluginContributions: 0,
  }));
  const batches = chunkMentions(twentyFive, MAX_MENTIONS_PER_COMMENT);
  assert.deepEqual(batches.map((b) => b.length), [10, 10, 5]);
  assert.ok(batches.every((b) => b.length <= 10));

  const comment = renderWelcomeComment(batches[0], { batchIndex: 0, totalBatches: batches.length });
  assert.match(comment, /\(1\/3\)/);
  assert.match(comment, /- @user1 — .*2 次 commit/);
  assert.match(comment, /- @user6 — .*1 条 issue/);
});

test("generateContributorBanners produces valid dark and light SVGs within 1 MB with no external image URLs", (t) => {
  const dir = mkdtempSync(path.join(tmpdir(), "fuyu-banner-test-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const avatarsDir = path.join(dir, "avatars");
  const outDir = path.join(dir, "out");
  mkdirSync(avatarsDir, { recursive: true });
  const tinyPng = Buffer.from(
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==",
    "base64",
  );
  writeFileSync(path.join(avatarsDir, "gh-TixXin.png"), tinyPng);

  const result = generateContributorBanners({
    dataset: sampleDataset(),
    avatarsDir,
    outDir,
    resizeAvatar: (filePath) => ({ bytes: readFileSync(filePath), mime: "image/png" }),
  });

  assert.ok(existsSync(result.darkPath));
  assert.ok(existsSync(result.lightPath));
  assert.ok(result.darkBytes > 0 && result.darkBytes <= BANNER_MAX_BYTES);
  assert.ok(result.lightBytes > 0 && result.lightBytes <= BANNER_MAX_BYTES);
  assert.match(result.hash, /^[0-9a-f]{10}$/);

  for (const svg of [result.darkSvg, result.lightSvg]) {
    assert.ok(svg.includes("浮屿群岛 · Contributors"));
    assert.ok(svg.includes("7 位伙伴 · 7 Contributors"));
    assert.ok(svg.includes(SYSTEM_FONT_STACK));
    assert.ok(svg.includes("起源"));
    assert.ok(svg.includes("主创"));
    assert.ok(svg.includes("核心"));
    assert.ok(svg.includes("data:image/png;base64,"));
    assert.equal(/href="https?:\/\//.test(svg), false);
  }
});

test("parseIssueArgs and diffShowcaseSections validate flags and report changed sections", () => {
  assert.deepEqual(parseIssueArgs([]), { previewDir: "", dryRun: true, apply: false, create: false, help: false });
  assert.deepEqual(parseIssueArgs(["--preview", "/tmp/p", "--dry-run"]), { previewDir: "/tmp/p", dryRun: true, apply: false, create: false, help: false });
  assert.match(parseIssueArgs(["--apply", "--dry-run"]).error, /cannot be used together/);
  assert.match(parseIssueArgs(["--preview"]).error, /requires a directory/);
  assert.match(parseIssueArgs(["--bogus"]).error, /Unknown argument/);

  const prev = "header\n\n## A\nsame\n\n## B\nold\n";
  const next = "header\n\n## A\nsame\n\n## B\nnew\n\n## C\nadded\n";
  assert.deepEqual(diffShowcaseSections(prev, next), ["B", "C"]);
});

test("--create only works with --apply", () => {
  assert.equal(parseIssueArgs(["--apply", "--create"]).create, true);
  assert.equal(parseIssueArgs(["--apply"]).create, false);
  assert.ok(parseIssueArgs(["--create"]).error);
});

test("--apply without --create never opens the issue or mentions anyone when none exists yet", async () => {
  const calls = [];
  const spawn = (cmd, args) => {
    calls.push([cmd, ...args].join(" "));
    return { status: 0, stdout: "[]", stderr: "" };
  };
  const result = await runContributorsIssue(
    { apply: true },
    { spawn, fetchPlugins: async () => [], log: () => {}, warn: () => {} },
  );
  assert.equal(result.created, false);
  assert.ok(result.newcomers.length > 0);
  assert.deepEqual(calls.filter((call) => /\bPOST\b|graphql|comments|lock/.test(call)), []);
});
