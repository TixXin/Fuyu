import assert from "node:assert/strict";
import test from "node:test";
import {
  cleanGeneratedTitle,
  createTodoNote,
  deleteTodoNote,
  parseTodoNotes,
  readNoteSummary,
  seedNotesFromLegacy,
  sortTodoNotes,
  toggleTodoNotePin,
  updateTodoNoteContent,
  updateTodoNoteTitle,
} from "../../../src/desktop/ui/features/todos/notes.ts";
import { droppedNoteImages, unreferencedNoteImages } from "../../../src/desktop/ui/features/todos/noteImages.ts";

test("sortTodoNotes keeps pinned notes first and orders each group by modifiedAt desc", () => {
  const n1 = createTodoNote("older", 100, "n1", false);
  const n2 = createTodoNote("newer", 300, "n2", false);
  const n3 = createTodoNote("pinned-old", 150, "n3", true);
  const n4 = createTodoNote("pinned-new", 250, "n4", true);
  assert.deepEqual(
    sortTodoNotes([n1, n2, n3, n4]).map((note) => note.id),
    ["n4", "n3", "n2", "n1"],
  );
});

test("updateTodoNoteContent updates modifiedAt while toggleTodoNotePin preserves modifiedAt", () => {
  const initial = [createTodoNote("first", 100, "n1")];
  const edited = updateTodoNoteContent(initial, "n1", "first\nsecond", 500);
  assert.equal(edited[0].content, "first\nsecond");
  assert.equal(edited[0].modifiedAt, 500);
  const pinned = toggleTodoNotePin(edited, "n1");
  assert.equal(pinned[0].pinned, true);
  assert.equal(pinned[0].modifiedAt, 500);
  const unpinned = toggleTodoNotePin(pinned, "n1");
  assert.equal("pinned" in unpinned[0], false);
  assert.equal(unpinned[0].modifiedAt, 500);
  assert.deepEqual(deleteTodoNote(unpinned, "n1"), []);
});

test("readNoteSummary splits title, second-line preview, and image count", () => {
  const summary = readNoteSummary("  - 项目备忘 \n- 第二行细节\n![截图](</kept/a.png>)\n第三行");
  assert.equal(summary.title, "项目备忘");
  assert.equal(summary.preview, "第二行细节 · 第三行");
  assert.equal(summary.imageCount, 1);
  assert.equal(summary.hasContent, true);
  const withExplicit = readNoteSummary("第一行正文\n第二行正文", "自定义标题");
  assert.equal(withExplicit.title, "自定义标题");
  assert.equal(withExplicit.preview, "第一行正文 · 第二行正文");
  const imageOnly = readNoteSummary("![截图](</kept/a.png>)");
  assert.equal(imageOnly.title, "");
  assert.equal(imageOnly.imageCount, 1);
  assert.equal(imageOnly.hasContent, true);
});

test("updateTodoNoteTitle and cleanGeneratedTitle normalize custom and AI titles", () => {
  const initial = [createTodoNote("内容", 100, "n1")];
  const titled = updateTodoNoteTitle(initial, "n1", "  AI 写作与文献思路  ", 200);
  assert.equal(titled[0].title, "AI 写作与文献思路");
  assert.equal(titled[0].modifiedAt, 200);
  const cleared = updateTodoNoteTitle(titled, "n1", "   ", 300);
  assert.equal("title" in cleared[0], false);
  assert.equal(cleanGeneratedTitle("「# 写作风格与 AI 交互。」\n多余解释"), "写作风格与 AI 交互");
});

test("seedNotesFromLegacy imports non-empty dailyNote and archived notes once, skipping template and empty days", () => {
  const seeded = seedNotesFromLegacy({
    notes: [],
    dailyNote: "今日新想法",
    currentDate: "2026-12-07",
    noteTemplate: "## 模板",
    now: 5000,
    archives: [
      { date: "2026-12-06", todos: [], dailyNote: "昨日备忘", savedAt: 4000, savedToDisk: false },
      { date: "2026-12-05", todos: [], dailyNote: "## 模板", savedAt: 3000, savedToDisk: false },
      { date: "2026-12-04", todos: [], dailyNote: "   ", savedAt: 2000, savedToDisk: false },
      { date: "2026-12-03", todos: [], dailyNote: "更早备忘", savedAt: 1000, savedToDisk: false },
    ],
  });
  assert.deepEqual(
    seeded.map((note) => [note.id, note.content, note.modifiedAt]),
    [
      ["legacy-daily-2026-12-07", "今日新想法", 5000],
      ["legacy-archive-2026-12-06", "昨日备忘", 4000],
      ["legacy-archive-2026-12-03", "更早备忘", 1000],
    ],
  );
  const kept = seedNotesFromLegacy({
    notes: [createTodoNote("existing", 9000, "custom-1")],
    dailyNote: "ignored",
    currentDate: "2026-12-07",
    archives: [{ date: "2026-12-06", todos: [], dailyNote: "ignored", savedAt: 4000, savedToDisk: false }],
  });
  assert.deepEqual(kept.map((note) => note.id), ["custom-1"]);
});

test("parseTodoNotes tolerates corrupt storage and deduplicates ids", () => {
  assert.deepEqual(parseTodoNotes("not-json"), []);
  const parsed = parseTodoNotes(JSON.stringify([
    { id: "a", content: "one", pinned: true, createdAt: 10, modifiedAt: 20 },
    { id: "a", content: "dup", createdAt: 30, modifiedAt: 40 },
    { id: "b", content: "two", createdAt: 15 },
  ]));
  assert.equal(parsed.length, 2);
  assert.equal(parsed[0].pinned, true);
  assert.equal(parsed[1].modifiedAt, 15);
});

test("noteImages protects and cleans up images referenced by standalone notes", () => {
  const path = "/kept/note-only.png";
  const note = createTodoNote(`思路\n![截图](<${path}>)`, 100, "n1");
  const edited = createTodoNote("剪切中", 200, "n1");
  assert.deepEqual(unreferencedNoteImages([path], { notes: [note] }), []);
  assert.deepEqual(droppedNoteImages({ notes: [note] }, { notes: [edited] }), []);
  assert.deepEqual(droppedNoteImages({ notes: [note] }, { notes: [] }), [path]);
});
