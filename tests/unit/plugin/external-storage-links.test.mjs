import assert from "node:assert/strict";
import { existsSync, lstatSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { deleteEntryOnDisk, pasteEntryOnDisk, renameEntryOnDisk } from "../../../plugins/v3/official/external-storage/src/ops.ts";

const scratch = mkdtempSync(join(tmpdir(), "fuyu-ext-links-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function setup(tag) {
  const inner = join(scratch, tag, "inner");
  const root = join(scratch, tag, "usb");
  mkdirSync(join(inner, "photos"), { recursive: true });
  mkdirSync(root, { recursive: true });
  writeFileSync(join(inner, "keep.txt"), "mine");
  writeFileSync(join(inner, "photos", "a.jpg"), "photo");
  const link = join(root, "link");
  symlinkSync(inner, link, "junction");
  const intact = () => {
    assert.deepEqual(readdirSync(inner).sort(), ["keep.txt", "photos"]);
    assert.equal(readFileSync(join(inner, "keep.txt"), "utf8"), "mine");
    assert.equal(readFileSync(join(inner, "photos", "a.jpg"), "utf8"), "photo");
  };
  return { inner, root, link, intact, drives: [{ id: tag, root, name: tag, totalBytes: 1, freeBytes: 1, removable: true }] };
}

const cut = (path, isDir = false) => ({ mode: "cut", path, name: "item", isDir });

test("files reached through a folder link that leaves the drive are not deleted, renamed or moved", async () => {
  const { root, link, intact, drives } = setup("through");
  writeFileSync(join(root, "own.txt"), "own");
  await assert.rejects(deleteEntryOnDisk(join(link, "keep.txt"), drives), /outside-drive/);
  await assert.rejects(deleteEntryOnDisk(join(link, "photos"), drives), /outside-drive/);
  assert.throws(() => renameEntryOnDisk(join(link, "keep.txt"), "gone.txt", drives), /outside-drive/);
  await assert.rejects(pasteEntryOnDisk(cut(join(link, "keep.txt")), root, drives), /outside-drive/);
  await assert.rejects(pasteEntryOnDisk(cut(join(root, "own.txt")), link, drives), /outside-drive/);
  intact();
  assert.deepEqual(readdirSync(root).sort(), ["link", "own.txt"]);
});

test("a folder link itself can be renamed, moved and deleted without touching what it points at", async () => {
  const { root, link, intact, drives } = setup("itself");
  mkdirSync(join(root, "Docs"));
  const renamed = renameEntryOnDisk(link, "shortcut", drives);
  await pasteEntryOnDisk(cut(renamed, true), join(root, "Docs"), drives);
  const moved = join(root, "Docs", "shortcut");
  assert.equal(lstatSync(moved).isSymbolicLink(), true);
  intact();
  await deleteEntryOnDisk(moved, drives);
  assert.deepEqual(readdirSync(join(root, "Docs")), []);
  intact();
});

test("deleting a folder that holds a link removes the link and leaves its target alone", async () => {
  const { inner, root, intact, drives } = setup("holds");
  mkdirSync(join(root, "Docs", "deep"), { recursive: true });
  symlinkSync(inner, join(root, "Docs", "deep", "link"), "junction");
  await deleteEntryOnDisk(join(root, "Docs"), drives);
  assert.equal(existsSync(join(root, "Docs")), false);
  intact();
});

test("a link that stays on the drive keeps working, and a dangling one can be deleted", async () => {
  const { root, drives } = setup("same");
  mkdirSync(join(root, "Real"));
  writeFileSync(join(root, "Real", "note.txt"), "x");
  symlinkSync(join(root, "Real"), join(root, "near"), "junction");
  await deleteEntryOnDisk(join(root, "near", "note.txt"), drives);
  assert.deepEqual(readdirSync(join(root, "Real")), []);
  rmSync(join(root, "Real"), { recursive: true });
  await deleteEntryOnDisk(join(root, "near"), drives);
  assert.equal(readdirSync(root).includes("near"), false);
});
