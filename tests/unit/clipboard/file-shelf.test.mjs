import assert from "node:assert/strict";
import test from "node:test";
import { formatFileSize, getFileKind, quickLookTargetOnSpace, shouldAcceptFileDrop } from "../../../src/desktop/ui/features/file-shelf/fileShelf.ts";

test("shelf icons follow the file extension, case-insensitively", () => {
  assert.equal(getFileKind("Photos", true), "folder");
  assert.equal(getFileKind("shot.PNG", false), "image");
  assert.equal(getFileKind("clip.mp4", false), "video");
  assert.equal(getFileKind("song.flac", false), "audio");
  assert.equal(getFileKind("backup.7z", false), "archive");
  assert.equal(getFileKind("report.docx", false), "text");
  assert.equal(getFileKind("setup.exe", false), "file");
  assert.equal(getFileKind("Makefile", false), "file");
  assert.equal(getFileKind(".gitignore", false), "file");
});

test("file sizes use binary units with one decimal below ten", () => {
  assert.equal(formatFileSize(0), "0 B");
  assert.equal(formatFileSize(-5), "0 B");
  assert.equal(formatFileSize(820), "820 B");
  assert.equal(formatFileSize(1_536), "1.5 KB");
  assert.equal(formatFileSize(15 * 1024 * 1024), "15 MB");
  assert.equal(formatFileSize(3 * 1024 ** 3), "3.0 GB");
  assert.equal(formatFileSize(Number.NaN), "0 B");
});

test("a drop reports the entries it added and whether they were all on the shelf already", async () => {
  const { getDropResult } = await import("../../../src/desktop/ui/features/file-shelf/fileShelf.ts");
  const before = [{ path: String.raw`C:\a.txt` }];
  const after = [
    { id: "2", path: String.raw`C:\b.txt` },
    { id: "1", path: String.raw`C:\a.txt` },
  ];
  assert.deepEqual(getDropResult(["C:/B.TXT"], before, after), { ids: ["2"], allExisting: false });
  assert.deepEqual(getDropResult([String.raw`c:\A.txt`], before, after), { ids: ["1"], allExisting: true });
  assert.deepEqual(getDropResult([String.raw`C:\a.txt`, String.raw`C:\b.txt`], before, after), { ids: ["2", "1"], allExisting: false });
  assert.deepEqual(getDropResult(["relative.txt"], before, after), { ids: [], allExisting: false });
});

test("clicks select entries like Explorer: plain, Ctrl-toggle and Shift-range", async () => {
  const { EMPTY_SELECTION, selectEntry, keepVisible, targetIds } = await import("../../../src/desktop/ui/features/file-shelf/selection.ts");
  const visible = ["a", "b", "c", "d"];
  let selection = selectEntry(EMPTY_SELECTION, visible, "b", "single");
  assert.deepEqual(selection, { ids: ["b"], anchor: "b" });
  selection = selectEntry(selection, visible, "d", "range");
  assert.deepEqual(selection.ids, ["b", "c", "d"]);
  selection = selectEntry(selection, visible, "a", "toggle");
  assert.deepEqual(selection.ids, ["a", "b", "c", "d"]);
  selection = selectEntry(selection, visible, "c", "toggle");
  assert.deepEqual(selection.ids, ["a", "b", "d"]);
  assert.deepEqual(targetIds(selection, "b"), ["a", "b", "d"]);
  assert.deepEqual(targetIds(selection, "c"), ["c"]);
  assert.deepEqual(keepVisible(selection, ["b", "c"]), { ids: ["b"], anchor: "c" });
  assert.deepEqual(keepVisible(selection, ["b"]), { ids: ["b"], anchor: null });
  assert.equal(keepVisible(selection, visible), selection);
});

test("the shelf search matches name or path, ignoring case and slash style", async () => {
  const { filterShelfItems } = await import("../../../src/desktop/ui/features/file-shelf/selection.ts");
  const items = [
    { name: "Report.docx", path: String.raw`D:\Work\Report.docx` },
    { name: "photo.png", path: String.raw`C:\Users\me\Pictures\photo.png` },
  ];
  assert.deepEqual(filterShelfItems(items, "  "), items);
  assert.deepEqual(filterShelfItems(items, "report").map((item) => item.name), ["Report.docx"]);
  assert.deepEqual(filterShelfItems(items, "users/ME").map((item) => item.name), ["photo.png"]);
  assert.deepEqual(filterShelfItems(items, "zzz"), []);
});

test("native file drop stays off when the shelf is disabled or collapsed with expand-on-drop off", () => {
  assert.equal(shouldAcceptFileDrop(false, true, "collapsed", "todo"), false);
  assert.equal(shouldAcceptFileDrop(false, true, "expanded", "shelf"), false);
  assert.equal(shouldAcceptFileDrop(true, true, "collapsed", "todo"), true);
  assert.equal(shouldAcceptFileDrop(true, false, "collapsed", "todo"), false);
  assert.equal(shouldAcceptFileDrop(true, false, "expanded", "todo"), false);
  assert.equal(shouldAcceptFileDrop(true, false, "expanded", "shelf"), true);
});

test("space triggers Quick Look only on macOS for a non-editing shelf selection", () => {
  const base = {
    supportsQuickLook: true,
    key: " ",
    code: "Space",
    altKey: false,
    ctrlKey: false,
    metaKey: false,
    shiftKey: false,
    menuOpen: false,
    editableTarget: false,
    selectedIds: ["s1", "s2"],
    anchorId: "s2",
  };
  assert.equal(quickLookTargetOnSpace(base), "s2");
  assert.equal(quickLookTargetOnSpace({ ...base, anchorId: "missing" }), "s1");
  assert.equal(quickLookTargetOnSpace({ ...base, selectedIds: [], anchorId: null }), null);
  assert.equal(quickLookTargetOnSpace({ ...base, supportsQuickLook: false }), null);
  assert.equal(quickLookTargetOnSpace({ ...base, editableTarget: true }), null);
  assert.equal(quickLookTargetOnSpace({ ...base, menuOpen: true }), null);
  assert.equal(quickLookTargetOnSpace({ ...base, metaKey: true }), null);
  assert.equal(quickLookTargetOnSpace({ ...base, key: "Enter", code: "Enter" }), null);
});
