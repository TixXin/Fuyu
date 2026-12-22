import assert from "node:assert/strict";
import { chmodSync, existsSync, lstatSync, mkdirSync, rmSync, statSync, symlinkSync, writeFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { sync } from "../../../scripts/mq/sync.mjs";
import { git, inRepos, lines, quietly, text } from "./syncRepos.mjs";

const put = (dir, file, content) => {
  mkdirSync(path.dirname(path.join(dir, file)), { recursive: true });
  writeFileSync(path.join(dir, file), content);
};
const status = (dir) => git(["status", "--porcelain", "--untracked-files=all"], dir);
const head = (dir) => git(["rev-parse", "HEAD"], dir);
const land = (dir, message) => {
  git(["add", "-A", "-f"], dir);
  git(["commit", "-q", "-m", message], dir);
  git(["push", "-q", "origin", "main"], dir);
};
const share = (from, to) => {
  git(["push", "-q", "origin", "main"], from);
  git(["pull", "-q", "--ff-only", "origin", "main"], to);
};

async function stopsWithoutTouching(main, same) {
  for (const diverged of [false, true]) {
    if (diverged) git(["update-ref", "refs/heads/main", git(["commit-tree", "HEAD^{tree}", "-p", "HEAD", "-m", "local work"], main)], main);
    const before = [head(main), status(main)];
    const said = await quietly(() => sync(main));
    same(said);
    assert.deepEqual([head(main), status(main)], before);
    assert.match(said, /left untouched/);
  }
}

const IN_THE_WAY = [
  ["a new file where origin adds a folder", "foo", "foo/x.txt"],
  ["a new folder where origin adds a file", "bar/z.txt", "bar"],
  ["a new file whose name differs only in case", "note.md", "Note.md"],
  ["an ignored file origin starts tracking", "local.ign", "local.ign"],
  ["an ignored file in a folder origin replaces with a file", "box/keep.ign", "box"],
];

for (const staged of [false, true]) {
  for (const [what, mine, theirs] of IN_THE_WAY) {
    test(`sync stops instead of losing ${what}${staged ? ", also once it is staged" : ""}`, (t) => inRepos(async ({ main, other, commit }) => {
      commit(main, ".gitignore", "*.ign\n", "ignore some files");
      share(main, other);
      put(main, mine, "only copy\n");
      if (theirs.toLowerCase() === mine.toLowerCase() && !existsSync(path.join(main, theirs))) return t.skip("this file system tells the two names apart");
      if (staged) git(["add", "-f", mine], main);
      put(other, theirs, "origin\n");
      land(other, "origin adds it");
      await stopsWithoutTouching(main, (said) => {
        assert.equal(text(main, mine), "only copy\n");
        assert.ok(said.toLowerCase().includes(mine.split("/")[0]), said);
      });
    }));
  }
}

test("sync stops when a staged rename moved a file into a folder that origin adds as a file", () => inRepos(async ({ main, other, commit }) => {
  commit(main, "a.md", lines(10), "add a");
  share(main, other);
  mkdirSync(path.join(main, "bar"));
  git(["mv", "a.md", "bar/z.md"], main);
  put(other, "bar", "origin\n");
  land(other, "origin adds bar");
  await stopsWithoutTouching(main, () => assert.equal(text(main, "bar/z.md"), lines(10)));
}));

test("when git cannot write one of the files, the others are put back, the cause is shown, and a later sync goes through", () => inRepos(async ({ main, other, commit }) => {
  commit(main, ".gitattributes", "*.locked filter=locked\n", "a filter that can fail");
  commit(main, "gone.txt", "gone\n", "add gone");
  commit(main, "swap", "file\n", "add swap");
  share(main, other);
  for (const file of ["gone.txt", "swap"]) rmSync(path.join(other, file));
  put(other, "a-new/deep.txt", "new\n");
  put(other, "swap/x.txt", "x\n");
  put(other, "f.txt", lines(10, { 1: "origin" }));
  put(other, "z.locked", "cannot be written\n");
  land(other, "origin changes many files");
  for (const [key, value] of [["clean", "cat"], ["smudge", "no-such-command-here"], ["required", "true"]]) git(["config", `filter.locked.${key}`, value], main);
  put(main, "mine.txt", "mine\n");
  const before = [head(main), status(main)];
  const said = await quietly(() => sync(main));
  assert.match(said, /smudge filter/);
  assert.match(said, /put back/);
  assert.doesNotMatch(said, /left untouched/);
  assert.deepEqual([head(main), status(main)], before);
  assert.equal(existsSync(path.join(main, "a-new")), false);
  assert.equal(text(main, "gone.txt") + text(main, "swap"), "gone\nfile\n");
  git(["config", "filter.locked.smudge", "cat"], main);
  await quietly(() => sync(main));
  assert.equal(head(main), head(other));
  assert.equal(status(main), "?? mine.txt");
  assert.equal(text(main, "swap/x.txt") + text(main, "a-new/deep.txt"), "x\nnew\n");
}));

test("an edited file that one side turned into a folder stops the sync instead of throwing", () => inRepos(async ({ main, other, commit }) => {
  commit(main, "a", "a\n", "add a");
  commit(main, "b", "b\n", "add b");
  share(main, other);
  rmSync(path.join(other, "a"));
  put(other, "a/x.txt", "x\n");
  put(other, "b", "b origin\n");
  land(other, "a becomes a folder");
  put(main, "a", "a edited\n");
  rmSync(path.join(main, "b"));
  put(main, "b/y.txt", "y\n");
  await stopsWithoutTouching(main, () => assert.equal(text(main, "a") + text(main, "b/y.txt"), "a edited\ny\n"));
}));

test("a file replaced with a link is never written through", (t) => inRepos(async ({ main, other, commit }) => {
  commit(main, "A.md", "same\n", "add A");
  commit(main, "C.md", "same\n", "add C");
  share(main, other);
  put(other, "C.md", "same\norigin\n");
  land(other, "origin edits C");
  rmSync(path.join(main, "C.md"));
  try {
    symlinkSync("A.md", path.join(main, "C.md"));
  } catch {
    return t.skip("links need extra rights here");
  }
  await stopsWithoutTouching(main, () => assert.equal(text(main, "A.md"), "same\n"));
  assert.ok(lstatSync(path.join(main, "C.md")).isSymbolicLink());
}));

test("an execute bit from origin arrives together with the merged edit", { skip: process.platform === "win32" && "no execute bit on Windows" }, () => inRepos(async ({ main, other, commit }) => {
  commit(main, "s.sh", lines(10), "add s");
  share(main, other);
  put(other, "s.sh", lines(10, { 1: "origin" }));
  chmodSync(path.join(other, "s.sh"), 0o755);
  land(other, "origin makes it executable");
  put(main, "s.sh", lines(10, { 8: "mine" }));
  await quietly(() => sync(main));
  assert.equal(text(main, "s.sh"), lines(10, { 1: "origin", 8: "mine" }));
  assert.ok(statSync(path.join(main, "s.sh")).mode & 0o100);
  assert.equal(git(["diff", "--summary"], main), "");
}));

test("the reason names the whole file and does not blame a race for a file marked assume-unchanged", () => inRepos(async ({ main, other, commit }) => {
  commit(main, "it's here.txt", "one\n", "add");
  share(main, other);
  put(other, "it's here.txt", "origin\n");
  land(other, "origin edits it");
  git(["update-index", "--assume-unchanged", "it's here.txt"], main);
  put(main, "it's here.txt", "mine, hidden from git status\n");
  await stopsWithoutTouching(main, (said) => {
    assert.match(said, / it's here\.txt: .*assume-unchanged/);
    assert.equal(text(main, "it's here.txt"), "mine, hidden from git status\n");
  });
}));
