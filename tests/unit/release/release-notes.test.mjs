import assert from "node:assert/strict";
import test from "node:test";
import { releaseNoteLines } from "../../../src/desktop/ui/features/updater/releaseNotes.ts";

const NOTES = `## 更新内容

- **插件**：新增插件市场，见 [文档](https://example.com)。
- 设置 \`todos.json\`

## 安装包

- \`fuyu_0.3.0_x64-setup.exe\`：安装包。

---

## What's New

- **Plugins**: a plugin market.

## Downloads

- \`setup.exe\`: installer.
`;

test("release notes keep the half in the interface language", () => {
  assert.deepEqual(releaseNoteLines(NOTES, "zh-CN"), [
    { kind: "heading", text: "更新内容" },
    { kind: "item", text: "插件：新增插件市场，见 文档。" },
    { kind: "item", text: "设置 todos.json" },
  ]);
  assert.deepEqual(releaseNoteLines(NOTES, "en"), [
    { kind: "heading", text: "What's New" },
    { kind: "item", text: "Plugins: a plugin market." },
  ]);
});

test("single-language notes are shown in every locale", () => {
  const notes = "Fixed a crash.\r\n\r\n- Faster start";
  const expected = [
    { kind: "text", text: "Fixed a crash." },
    { kind: "item", text: "Faster start" },
  ];
  assert.deepEqual(releaseNoteLines(notes, "en"), expected);
  assert.deepEqual(releaseNoteLines(notes, "zh-CN"), expected);
});

test("notes without the rule between the languages still split at the English heading", () => {
  const zh = "## 关于这个版本\n\n第三个测试版。\n\n## 更新内容\n\n- 修好了闪退\n\n";
  const en = "## About this release\n\nThird beta.\n\n## What's New\n\n- Fixed a crash\n";
  for (const notes of [zh + en, `${zh}---\n\n${en}`, (zh + en).replaceAll("\n", "\r\n")]) {
    assert.deepEqual(releaseNoteLines(notes, "zh-CN").map((line) => line.text), ["关于这个版本", "第三个测试版。", "更新内容", "修好了闪退"]);
    assert.deepEqual(releaseNoteLines(notes, "en").map((line) => line.text), ["About this release", "Third beta.", "What's New", "Fixed a crash"]);
  }
});
