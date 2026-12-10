import assert from "node:assert/strict";
import test from "node:test";
import { readArchiveNote } from "../../../src/desktop/ui/features/todos/archiveNote.ts";

test("readArchiveNote reports empty state for blank or missing notes", () => {
  assert.deepEqual(readArchiveNote(""), { hasNote: false, body: "", summary: "", imageCount: 0 });
  assert.deepEqual(readArchiveNote("   \n\t  "), { hasNote: false, body: "", summary: "", imageCount: 0 });
  assert.deepEqual(readArchiveNote(null), { hasNote: false, body: "", summary: "", imageCount: 0 });
  assert.deepEqual(readArchiveNote(undefined), { hasNote: false, body: "", summary: "", imageCount: 0 });
});

test("readArchiveNote preserves multiline body while collapsing summary and stripping Windows/macOS image tags", () => {
  const raw = [
    "上午复盘接口超时",
    "",
    "下午补齐归档回归测试 ![截图](<C:\\Users\\Alice\\AppData\\Local\\Fuyu\\kept\\shot 1.png>)",
    "![Screenshot](</Users/alice/.fuyu/screenshots/kept/shot_2.png>)",
    "![重复引用](</Users/alice/.fuyu/screenshots/kept/shot_2.png>)",
  ].join("\r\n");

  assert.deepEqual(readArchiveNote(raw), {
    hasNote: true,
    body: "上午复盘接口超时\n\n下午补齐归档回归测试",
    summary: "上午复盘接口超时 · 下午补齐归档回归测试",
    imageCount: 2,
  });
});

test("readArchiveNote marks image-only archived notes as present without raw markdown tags", () => {
  const raw = "![截图](<D:\\Notes\\kept\\Fuyu_2026-12-04.png>)";
  assert.deepEqual(readArchiveNote(raw), {
    hasNote: true,
    body: "",
    summary: "",
    imageCount: 1,
  });
});
