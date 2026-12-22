import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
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
  const file = place();
  mkdirSync(file.path);
  writeFileSync(join(file.path, "inside"), "mine");
  const found = file.load();
  assert.deepEqual([found.state, found.value, found.restored, found.kept], ["unreadable", null, false, null]);
  assert.deepEqual(file.names(), ["x.json"]);
  file.save(text(4));
  assert.equal(file.at("x.json"), text(4));
  assert.equal(file.at(join("x.json.bad-1234", "inside")), "mine");
});

test("nothing is written when the damaged file cannot be kept", () => {
  const file = place({ "x.json": "{ half" });
  mkdirSync(`${file.path}.bad-1234`);
  writeFileSync(join(`${file.path}.bad-1234`, "taken"), "");
  assert.throws(() => file.save(text(5)));
  assert.equal(file.at("x.json"), "{ half");
});
