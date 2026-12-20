import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import vm from "node:vm";
import { latestNotesVersion, parseReleaseNotes } from "../../../scripts/release/share-card-notes.mjs";

const TEMPLATE = readFileSync("scripts/release/share-card.html", "utf8");
const LABELS = {
  zh: { updated: "浮屿已更新", notes: "更新说明", update: "在 设置 → 关于 里更新", fixes: "修复", section: "更新内容" },
  en: { updated: "Fuyu updated", notes: "Release notes", update: "Update from Settings → About", fixes: "Fixes", section: "What's new" },
};

function renderShareCard(sections, lang = "zh", version = "0.3.19-beta.3") {
  const script = TEMPLATE.match(/<script>([\s\S]*?)<\/script>/)?.[1];
  assert.ok(script, "share-card.html should contain a script block");
  const data = { version, date: "2026-12-20", labels: LABELS[lang], sections };
  const code = script
    .replace("__DATA__", () => JSON.stringify(data).replace(/</g, "\\u003c"))
    .replace("__ICON__", () => JSON.stringify("<svg></svg>").replace(/</g, "\\u003c"));
  const card = { innerHTML: "", getBoundingClientRect: () => ({ height: 800 }) };
  const makeCol = () => ({
    items: [],
    insertAdjacentHTML(_pos, html) {
      this.items.push(html);
    },
    get lastElementChild() {
      return { getBoundingClientRect: () => ({ height: 120 }) };
    },
  });
  const cols = { col0: makeCol(), col1: makeCol() };
  const gridClasses = new Set();
  const grid = { classList: { add: (name) => gridClasses.add(name) } };
  const body = { dataset: {} };
  const document = {
    body,
    getElementById(id) {
      if (id === "card") return card;
      if (id === "grid") return card.innerHTML.includes('id="grid"') ? grid : null;
      if (id === "col0" || id === "col1") return card.innerHTML.includes(`id="${id}"`) ? cols[id] : null;
      return null;
    },
  };
  vm.runInNewContext(code, { document });
  return { html: card.innerHTML, cols, gridClasses, height: body.dataset.height };
}

test("latestNotesVersion compares versions, not file names", () => {
  const files = ["README.md", "v0.3.9.md", "v0.3.12-beta.1.md", "v0.3.12-beta.10.md", "v0.3.12-beta.2.md", "v0.3.11.md"];
  assert.equal(latestNotesVersion(files), "0.3.12-beta.10");
  assert.equal(latestNotesVersion([...files, "v0.3.12.md"]), "0.3.12");
  assert.equal(latestNotesVersion(["README.md"]), null);
});

const GROUPED = [
  "## 关于这个版本",
  "",
  "**下载**：[Windows](https://example.invalid/a.exe)",
  "",
  "## 更新内容",
  "",
  "### 截图",
  "",
  "- **新标注工具**：模糊、直线，按 `X` 打码。",
  "- （Mac）**能录屏了**：区域录屏。",
  "- （Windows）**全屏游戏不再截成黑屏**。",
  "",
  "### 修复",
  "",
  "- （Windows）歌手名不再带着 `专辑名`。",
  "",
  "---",
  "",
  "## About this release",
  "",
  "## What's New",
  "",
  "### Screenshots",
  "",
  "- **New markup tools**: blur and lines.",
  "- (Mac) **Screen recording**: record a region.",
  "",
  "### Fixes",
  "",
  "- (Windows) Artist names no longer carry the album.",
  "",
  "## Downloads",
  "",
  "- `Fuyu.exe`: installer.",
].join("\r\n");

test("grouped notes keep their sections, platforms and fixes in both languages", () => {
  const { zh, en } = parseReleaseNotes(GROUPED);
  assert.deepEqual(zh, [
    { title: "截图", fix: false, items: [
      { title: "新标注工具", desc: "模糊、直线，按 X 打码。", platform: null, children: [] },
      { title: "能录屏了", desc: "区域录屏。", platform: "Mac", children: [] },
      { title: "全屏游戏不再截成黑屏", desc: "", platform: "Windows", children: [] },
    ] },
    { title: "", fix: true, items: [{ title: "歌手名不再带着 专辑名。", desc: "", platform: "Windows", children: [] }] },
  ]);
  assert.deepEqual(en.map((section) => [section.title, section.fix, section.items.map((item) => [item.title, item.platform])]), [
    ["Screenshots", false, [["New markup tools", null], ["Screen recording", "Mac"]]],
    ["", true, [["Artist names no longer carry the album.", "Windows"]]],
  ]);
});

const FLAT = [
  "## 更新内容",
  "",
  "- **岛可以吸附到底边**：设置 → 位置。",
  "- **歌词**：",
  "  - 前奏时显示（新）：可以选。",
  "- **修复**：",
  "  - 歌词不再卡住。",
  "  - （Mac）四指切换桌面时岛不再消失。",
  "",
  "---",
].join("\n");

test("flat notes turn the bold 修复 item's sub-items into the fixes section", () => {
  const { zh, en } = parseReleaseNotes(FLAT);
  assert.deepEqual(zh.map((section) => [section.title, section.fix, section.items.map((item) => item.title)]), [
    ["", false, ["岛可以吸附到底边", "歌词"]],
    ["", true, ["歌词不再卡住。", "四指切换桌面时岛不再消失。"]],
  ]);
  assert.equal(zh[1].items[1].platform, "Mac");
  assert.deepEqual(zh[0].items[1].children, [{ title: "前奏时显示（新）：可以选。", desc: "", platform: null, children: [] }]);
  assert.deepEqual(en, []);
});

test("ungrouped and single-section notes render inside a valid .tile card with platform chips, not .tile0", () => {
  const ungrouped = [
    "## 更新内容",
    "",
    "- **（Windows）桌面层窗口回得来**：切换壁纸后自动恢复。",
    "- **启动失败原因更好懂**：直接显示出错行。",
    "- **修复**：",
    "  - （Windows）任务栏闪烁不再重复提醒。",
    "",
    "---",
    "",
    "## What's New",
    "",
    "- **(Windows) Desktop windows come back**: recover after wallpaper switch.",
    "- **Clearer start-up errors**: show the failing line.",
    "- **Fixes**:",
    "  - (Windows) Flashing taskbar icon no longer repeats alerts.",
  ].join("\n");
  const { zh, en } = parseReleaseNotes(ungrouped);

  const renderedZh = renderShareCard(zh, "zh");
  assert.doesNotMatch(renderedZh.html, /class="tile\d/);
  assert.match(renderedZh.html, /<div class="grid one" id="grid"><div class="tile"><h3>更新内容<\/h3><ul>/);
  assert.match(renderedZh.html, /<li>桌面层窗口回得来<span class="chip">Windows<\/span><\/li>/);
  assert.match(renderedZh.html, /<div class="tile fix wide"><h3>修复 · 1<\/h3>/);

  const renderedEn = renderShareCard(en, "en");
  assert.doesNotMatch(renderedEn.html, /class="tile\d/);
  assert.match(renderedEn.html, /<div class="grid one" id="grid"><div class="tile"><h3>What's new<\/h3><ul>/);
  assert.match(renderedEn.html, /<li>Desktop windows come back<span class="chip">Windows<\/span><\/li>/);

  const singleGroup = parseReleaseNotes(GROUPED).zh;
  const renderedSingle = renderShareCard(singleGroup, "zh");
  assert.doesNotMatch(renderedSingle.html, /class="tile\d/);
  assert.match(renderedSingle.html, /<div class="grid one" id="grid"><div class="tile"><h3>截图<\/h3><ul>/);
});

test("when every normal section becomes wide, no empty two-column grid is rendered", () => {
  const twoEqual = [
    "## 更新内容",
    "",
    "### 第一组",
    "- **功能甲**：说明。",
    "- **功能乙**：说明。",
    "",
    "### 第二组",
    "- **功能丙**：说明。",
    "- **功能丁**：说明。",
  ].join("\n");
  const { zh } = parseReleaseNotes(twoEqual);
  const rendered = renderShareCard(zh, "zh");
  assert.doesNotMatch(rendered.html, /id="grid"/);
  assert.match(rendered.html, /<div class="tile wide"><h3>第一组<\/h3>/);
  assert.match(rendered.html, /<div class="tile wide"><h3>第二组<\/h3>/);
});
