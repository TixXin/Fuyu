import assert from "node:assert/strict";
import { chmodSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, symlinkSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { listTree, removeCopied } from "../../../plugins/v3/official/external-storage/src/moveTree.ts";
import { pasteEntryOnDisk } from "../../../plugins/v3/official/external-storage/src/ops.ts";
import { TEXT } from "../../../plugins/v3/official/external-storage/src/text.ts";

const scratch = mkdtempSync(join(tmpdir(), "fuyu-ext-move-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

async function copied(tag) {
  const source = join(scratch, tag, "source");
  const target = join(scratch, tag, "target");
  mkdirSync(join(source, "sub"), { recursive: true });
  for (const name of ["a.txt", "b.txt", join("sub", "c.txt")]) writeFileSync(join(source, name), "same");
  const device = statSync(source).dev;
  const listed = await listTree(source, device);
  cpSync(source, target, { recursive: true });
  return { source, target, finish: () => removeCopied(source, target, listed, device) };
}

test("a folder that did not change during the copy leaves nothing behind", async () => {
  const { source, target, finish } = await copied("clean");
  chmodSync(join(source, "a.txt"), 0o444);
  chmodSync(join(target, "a.txt"), 0o444);
  assert.equal(await finish(), 0);
  assert.equal(existsSync(source), false);
  assert.deepEqual(readdirSync(target).sort(), ["a.txt", "b.txt", "sub"]);
  assert.equal(statSync(join(target, "a.txt")).mode & 0o200, 0);
});

test("files added or changed during the copy stay in the old place", async () => {
  const { source, finish } = await copied("changed");
  writeFileSync(join(source, "sub", "new.txt"), "new");
  writeFileSync(join(source, "a.txt"), "longer than before");
  utimesSync(join(source, "b.txt"), new Date(), new Date(Date.now() + 60_000));
  assert.equal(await finish(), 3);
  assert.equal(readFileSync(join(source, "sub", "new.txt"), "utf8"), "new");
  assert.equal(readFileSync(join(source, "a.txt"), "utf8"), "longer than before");
  assert.deepEqual(readdirSync(join(source, "sub")), ["new.txt"]);
});

test("files that did not arrive whole stay in the old place", async () => {
  const { source, target, finish } = await copied("short");
  writeFileSync(join(target, "a.txt"), "sa");
  rmSync(join(target, "sub", "c.txt"));
  assert.equal(await finish(), 2);
  assert.deepEqual([readdirSync(source).sort(), readdirSync(join(source, "sub"))], [["a.txt", "sub"], ["c.txt"]]);
});

test("a drive pulled out before the originals are gone never counts as done", async () => {
  const { source, target, finish } = await copied("pulled");
  rmSync(join(scratch, "pulled"), { recursive: true });
  assert.equal(await finish(), 3);
  const gone = await copied("deleted");
  rmSync(gone.source, { recursive: true });
  assert.equal(await gone.finish(), 0);
  assert.deepEqual([existsSync(source), existsSync(target)], [false, false]);
});

test("copied files keep their modification date", async () => {
  const root = join(scratch, "dates");
  const taken = new Date("2020-05-04T03:02:00Z");
  mkdirSync(join(root, "Photos", "sub"), { recursive: true });
  mkdirSync(join(root, "to"));
  for (const name of ["a.jpg", join("sub", "b.jpg")]) {
    writeFileSync(join(root, "Photos", name), "photo");
    utimesSync(join(root, "Photos", name), taken, taken);
  }
  chmodSync(join(root, "Photos", "a.jpg"), 0o444);
  const drives = [{ id: "d", root, name: "d", totalBytes: 1, freeBytes: 1, removable: true }];
  const done = await pasteEntryOnDisk({ mode: "copy", driveId: "d", path: join(root, "Photos"), name: "Photos", isDir: true }, join(root, "to"), drives);
  for (const name of ["a.jpg", join("sub", "b.jpg")]) assert.equal(statSync(join(done.path, name)).mtimeMs, taken.getTime());
});

test("a link that was not copied as the same link stays, and its target is left alone", async () => {
  const inner = join(scratch, "inner");
  mkdirSync(inner);
  writeFileSync(join(inner, "mine.txt"), "mine");
  const source = join(scratch, "link", "source");
  const target = join(scratch, "link", "target");
  mkdirSync(source, { recursive: true });
  mkdirSync(target, { recursive: true });
  symlinkSync(inner, join(source, "same"), "junction");
  symlinkSync(inner, join(source, "other"), "junction");
  const device = statSync(source).dev;
  const listed = await listTree(source, device);
  symlinkSync(inner, join(target, "same"), "junction");
  symlinkSync(scratch, join(target, "other"), "junction");
  assert.equal(await removeCopied(source, target, listed, device), 1);
  assert.deepEqual(readdirSync(source), ["other"]);
  assert.equal(readFileSync(join(inner, "mine.txt"), "utf8"), "mine");
});

test("the message says how many items are still in the old place", () => {
  assert.match(TEXT["zh-CN"].pastedPartly("照片", 3), /照片.*3 项/);
  assert.match(TEXT.en.pastedPartly("Photos", 1), /1 item is/);
  assert.match(TEXT.en.pastedPartly("Photos", 3), /3 items are/);
});
