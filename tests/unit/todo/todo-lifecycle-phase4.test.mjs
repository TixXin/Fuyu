import assert from "node:assert/strict";
import test from "node:test";
import {
  collectTodoImageReferences,
  droppedNoteImages,
  isExportedArchive,
} from "../../../src/desktop/ui/features/todos/noteImages.ts";
import {
  createTodoNote,
  dailyNoteIdForDate,
  findDailyNote,
  normalizeTodoNotes,
  projectDailyNoteFromNotes,
  seedNotesFromLegacy,
  syncDailyNoteIntoNotes,
} from "../../../src/desktop/ui/features/todos/notes.ts";

test("legacy notes without dailyDate normalize cleanly and seedNotesFromLegacy attaches dailyDate", () => {
  const legacy = normalizeTodoNotes([
    { id: "old-1", content: "历史笔记", createdAt: 100, modifiedAt: 200 },
    { id: "bad-date", content: "坏日期", createdAt: 100, modifiedAt: 200, dailyDate: "2026-02-30" },
  ]);
  assert.equal("dailyDate" in legacy[0], false);
  assert.equal("dailyDate" in legacy[1], false);

  const seeded = seedNotesFromLegacy({
    notes: [],
    dailyNote: "今日思考",
    currentDate: "2026-12-07",
    archives: [
      { date: "2026-12-06", todos: [], dailyNote: "昨日复盘", savedAt: 500, savedToDisk: false },
    ],
    now: 1000,
  });
  assert.equal(seeded[0].id, "legacy-daily-2026-12-07");
  assert.equal(seeded[0].dailyDate, "2026-12-07");
  assert.equal(seeded[1].id, "legacy-archive-2026-12-06");
  assert.equal(seeded[1].dailyDate, "2026-12-06");
});

test("dailyNote and notes[] stay bidirectionally projected with deterministic dailyDate ids", () => {
  const skippedTemplate = syncDailyNoteIntoNotes([], "2026-12-07", "## 模板", {
    now: 100,
    noteTemplate: "## 模板",
  });
  assert.deepEqual(skippedTemplate, []);

  const created = syncDailyNoteIntoNotes([], "2026-12-07", "上午计划", { now: 200 });
  assert.equal(created.length, 1);
  assert.equal(created[0].id, dailyNoteIdForDate("2026-12-07"));
  assert.equal(created[0].dailyDate, "2026-12-07");
  assert.equal(findDailyNote(created, "2026-12-07")?.content, "上午计划");

  const updated = syncDailyNoteIntoNotes(created, "2026-12-07", "上午计划\n下午复盘", { now: 300 });
  assert.equal(updated.length, 1);
  assert.equal(updated[0].id, "daily-2026-12-07");
  assert.equal(updated[0].content, "上午计划\n下午复盘");
  assert.equal(updated[0].modifiedAt, 300);

  assert.equal(projectDailyNoteFromNotes(created, updated, "2026-12-07", "上午计划"), "上午计划\n下午复盘");
  assert.equal(projectDailyNoteFromNotes(updated, [], "2026-12-07", "上午计划\n下午复盘"), "");
  assert.equal(projectDailyNoteFromNotes([], [], "2026-12-07", ""), null);
});

test("unified 4-source image reference graph protects exported archives, shared refs, and in-editor cuts while reclaiming orphans", () => {
  const imgShared = "/kept/shared.png";
  const imgExported = "/kept/exported.png";
  const imgUnexported = "/kept/unexported.png";
  const imgOnlyNote = "/kept/only-note.png";

  const exportedArchive = {
    date: "2026-11-01",
    todos: [],
    dailyNote: `导出过\n![截图](<${imgExported}>)`,
    savedToDisk: true,
    filePath: "D:\\notes\\2026-11-01.md",
  };
  const unexportedArchive = {
    date: "2026-11-02",
    todos: [{ note: `![截图](<${imgShared}>)` }],
    dailyNote: `未导出\n![截图](<${imgUnexported}>)`,
    savedToDisk: false,
  };
  const permanentNote = createTodoNote(`共享\n![截图](<${imgShared}>)\n![截图](<${imgOnlyNote}>)`, 100, "n1", false, "2026-12-06");

  assert.equal(isExportedArchive(exportedArchive), true);
  assert.equal(isExportedArchive(unexportedArchive), false);

  const refs = collectTodoImageReferences({
    todos: [],
    scheduled: [],
    notes: [permanentNote],
    archives: [exportedArchive, unexportedArchive],
  });
  assert.deepEqual([...refs].sort(), [imgExported, imgOnlyNote, imgShared, imgUnexported].sort());

  const droppedOnExpire = droppedNoteImages(
    { todos: [], scheduled: [], notes: [permanentNote], archives: [exportedArchive, unexportedArchive] },
    { todos: [], scheduled: [], notes: [permanentNote], archives: [] },
  );
  assert.deepEqual(droppedOnExpire, [imgUnexported]);

  const cutInEditor = createTodoNote("剪切中", 200, "n1", false, "2026-12-06");
  assert.deepEqual(
    droppedNoteImages({ notes: [permanentNote] }, { notes: [cutInEditor] }),
    [],
  );

  assert.deepEqual(
    droppedNoteImages({ notes: [permanentNote] }, { notes: [] }).sort(),
    [imgOnlyNote, imgShared].sort(),
  );
});
