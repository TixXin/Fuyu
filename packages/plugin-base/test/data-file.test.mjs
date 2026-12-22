import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { readDataFile, writeDataFile } from "../src/host/data-file.mjs";

const cleanup = [];
after(() => cleanup.forEach((dir) => rmSync(dir, { recursive: true, force: true })));

const now = () => 1234;
const parse = (raw) => {
  if (!Array.isArray(raw?.items)) throw new Error("no items");
  return raw.items;
};
const text = (...items) => JSON.stringify({ items });

function place(files = {}) {
  const dir = mkdtempSync(join(tmpdir(), "data-file-"));
  cleanup.push(dir);
  for (const [name, content] of Object.entries(files)) writeFileSync(join(dir, name), content);
  const path = join(dir, "x.json");
  return { path, names: () => readdirSync(dir).sort(), at: (name) => readFileSync(join(dir, name), "utf8"), load: () => readDataFile(path, parse, { now }), save: (value) => writeDataFile(path, value, parse, { now }) };
}

test("a first start finds nothing and writes nothing", () => {
  const file = place();
  const found = file.load();
  assert.deepEqual([found.state, found.value, found.restored, found.problem], ["missing", null, false, null]);
  assert.deepEqual(file.names(), []);
});

test("a good file is read, and its copy follows it", () => {
  const file = place({ "x.json": text(1), "x.json.bak": text(0) });
  assert.deepEqual(file.load().value, [1]);
  assert.equal(file.at("x.json.bak"), text(1));
  file.save(text(2));
  assert.equal(file.at("x.json"), text(2));
  assert.equal(file.at("x.json.bak"), text(2));
  assert.deepEqual(file.names(), ["x.json", "x.json.bak"]);
});

test("damaged content is kept under another name and the copy is used, also when it has the wrong shape", () => {
  for (const bad of ["{ half", "\0\0\0", "null", "{}"]) {
    const file = place({ "x.json": bad, "x.json.bak": text(7) });
    const found = file.load();
    assert.deepEqual([found.state, found.value, found.restored], ["damaged", [7], true]);
    assert.equal(file.at("x.json.bad-1234"), bad);
    assert.deepEqual(file.load().value, [7]);
  }
});

test("a file damaged while running is kept when the next save replaces it", () => {
  const file = place({ "x.json": "{ half" });
  file.save(text(3));
  assert.equal(file.at("x.json.bad-1234"), "{ half");
  assert.equal(file.at("x.json"), text(3));
});

test("a file that cannot be read stays in place, and is never written over", () => {
  for (const copy of [null, text(3)]) {
    const file = place(copy ? { "x.json.bak": copy } : {});
    const before = copy ? ["x.json", "x.json.bak"] : ["x.json"];
    mkdirSync(file.path);
    writeFileSync(join(file.path, "inside"), "mine");
    assert.throws(() => file.save(text(4)), { code: "file-unreadable" });
    const found = file.load();
    assert.deepEqual([found.state, found.value, found.restored, found.kept], ["unreadable", copy ? [3] : null, copy !== null, null]);
    assert.throws(() => file.save(text(4)), { code: "file-unreadable" });
    assert.deepEqual(file.names(), before);
    assert.equal(file.at(join("x.json", "inside")), "mine");

    renameSync(file.path, `${file.path}.elsewhere`);
    writeFileSync(file.path, text(5));
    assert.throws(() => file.save(text(4)), { code: "file-unreadable" });
    assert.equal(file.at("x.json"), text(5));
    assert.deepEqual(file.load().value, [5]);
    file.save(text(5, 4));
    assert.equal(file.at("x.json"), text(5, 4));
  }
});

test("nothing is written when the damaged file cannot be kept", () => {
  const file = place({ "x.json": "{ half" });
  mkdirSync(`${file.path}.bad-1234`);
  writeFileSync(join(`${file.path}.bad-1234`, "taken"), "");
  assert.throws(() => file.save(text(5)));
  assert.equal(file.at("x.json"), "{ half");
});

test("a casual read after a file comes back does not clear the guard for an older caller", () => {
  const file = place();
  mkdirSync(file.path);
  const old = file.load();
  assert.equal(old.state, "unreadable");
  renameSync(file.path, `${file.path}.elsewhere`);
  writeFileSync(file.path, text(5));
  assert.deepEqual(file.load().value, [5]);
  assert.throws(() => writeDataFile(file.path, text(4), parse, { now, rev: old.rev }), { code: "file-unreadable" });
  assert.equal(file.at("x.json"), text(5));
  const fresh = file.load();
  writeDataFile(file.path, text(5, 4), parse, { now, rev: fresh.rev });
  assert.equal(file.at("x.json"), text(5, 4));
});

test("whoever saved last may write again after the file was deleted or damaged, but joins what another program wrote first", () => {
  for (const [hurt, kept] of [[(file) => rmSync(file.path), []], [(file) => writeFileSync(file.path, "{ half"), ["x.json.bad-1234"]]]) {
    const file = place({ "x.json": text(1) });
    let { rev } = file.load();
    rev = writeDataFile(file.path, text(2), parse, { now, rev });
    hurt(file);
    rev = writeDataFile(file.path, text(3), parse, { now, rev });
    writeDataFile(file.path, text(4), parse, { now, rev });
    assert.equal(file.at("x.json"), text(4));
    assert.deepEqual(file.names().filter((name) => name.includes(".bad-")), kept);
  }
  const file = place({ "x.json": text(1) });
  const { rev } = file.load();
  writeFileSync(file.path, text(9));
  for (let i = 0; i < 2; i += 1) assert.throws(() => writeDataFile(file.path, text(2), parse, { now, rev }), { code: "file-changed" });
  assert.equal(file.at("x.json"), text(9));
  writeDataFile(file.path, text(9, 2), parse, { now, rev: file.load().rev });
  assert.equal(file.at("x.json"), text(9, 2));
});
