import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { mergeRung } from "../../../plugins/v3/official/alarm/src/storage.ts";
import { mergeReminded } from "../../../plugins/v3/official/countdown/src/reminders.ts";
import { LONGEST_WAIT_MS, SETTLE_MS, openOwnFile, refusedWrite, storedObject } from "../src/index.mjs";
import { refusalText } from "../src/refusal.mjs";

const cleanup = [];
const warn = console.warn;
before(() => {
  console.warn = () => {};
});
after(() => {
  console.warn = warn;
  cleanup.forEach((dir) => rmSync(dir, { recursive: true, force: true }));
});

const text = (...items) => `${JSON.stringify({ items }, null, 2)}\n`;

function place(files = {}) {
  const dir = mkdtempSync(join(tmpdir(), "own-data-file-"));
  cleanup.push(dir);
  for (const [name, content] of Object.entries(files)) {
    if (content === null) mkdirSync(join(dir, name));
    else writeFileSync(join(dir, name), content);
  }
  const handlers = {};
  const backs = [];
  const timers = { every: [], later: [] };
  const timer = (list) => (run, ms) => {
    const entry = { run, ms };
    list.push(entry);
    return () => void list.splice(0, list.length, ...list.filter((other) => other !== entry));
  };
  const file = openOwnFile(join(dir, "x.json"), {
    parse: (raw) => storedObject(raw, "items").items ?? [],
    locale: () => "en",
    every: timer(timers.every),
    later: timer(timers.later),
    back: (loaded) => backs.push(loaded),
  });
  const edit = file.editing({ handle: (method, handler) => (handlers[method] = handler) });
  return {
    file,
    edit,
    handlers,
    backs,
    timers,
    names: () => readdirSync(dir).sort(),
    at: (name) => readFileSync(join(dir, name), "utf8"),
    put: (name, content) => {
      rmSync(join(dir, name), { recursive: true, force: true });
      writeFileSync(join(dir, name), content);
    },
    block: (name) => {
      rmSync(join(dir, name), { recursive: true, force: true });
      mkdirSync(join(dir, name));
    },
  };
}

const bad = (names) => names.filter((name) => name.includes(".bad-"));

test("only an empty folder counts as a first start", () => {
  const first = place();
  assert.deepEqual(first.file.load(), { value: null, fresh: true });
  assert.deepEqual(first.names(), []);
  const lost = place({ "x.json.bad-1234": "{ half" });
  assert.deepEqual(lost.file.load(), { value: null, fresh: false });
  assert.equal(lost.file.waiting(), false);
});

test("a file that cannot be read is waited for, with or without a backup", () => {
  for (const copy of [undefined, text(3)]) {
    const place1 = place({ "x.json": null, ...(copy ? { "x.json.bak": copy } : {}) });
    const names = place1.names();
    assert.deepEqual(place1.file.load(), { value: copy ? [3] : null, fresh: false });
    assert.equal(place1.file.waiting(), true);
    assert.throws(() => place1.file.save({ items: [4] }), { code: "file-unreadable" });
    assert.deepEqual(place1.names(), names);
  }
});

test("a missing file whose backup cannot be read is waited for, not taken for a first start", () => {
  const { file, put, backs, timers, at } = place({ "x.json.bak": null });
  assert.deepEqual(file.load(), { value: null, fresh: false });
  assert.equal(file.waiting(), true);
  put("x.json.bak", text(6));
  timers.every[0].run();
  assert.deepEqual(backs, [{ value: [6], fresh: false }]);
  assert.equal(at("x.json"), text(6));
});

test("a damaged file is kept aside and the backup is written back at once", () => {
  const { file, names, at } = place({ "x.json": "{ half", "x.json.bak": text(7) });
  assert.deepEqual(file.load(), { value: [7], fresh: false });
  assert.equal(at("x.json"), text(7));
  assert.equal(at(bad(names())[0]), "{ half");
});

test("a damaged file without a backup starts empty and never as a first start", () => {
  const { file, names } = place({ "x.json": "{ half" });
  assert.deepEqual(file.load(), { value: null, fresh: false });
  assert.equal(bad(names()).length, 1);
  assert.deepEqual(file.load(), { value: null, fresh: false });
  file.save({ items: [1] });
  assert.deepEqual(file.load(), { value: [1], fresh: false });
});

test("changes are refused while waiting and accepted once the file is back, which is told once", () => {
  const { file, edit, handlers, put, backs, timers, at } = place({ "x.json": null });
  file.load();
  edit("add", ({ item }) => file.save({ items: [...(backs.at(-1)?.value ?? []), item] }));
  assert.throws(() => handlers.add({ item: 2 }), { code: "file-unreadable" });
  timers.every[0].run();
  assert.equal(backs.length, 0);
  put("x.json", text(1));
  handlers.add({ item: 2 });
  assert.equal(at("x.json"), text(1, 2));
  assert.equal(backs.length, 1);
  assert.equal(timers.every.length, 0);
});

test("a whole list made from the stale view does not replace the one that just came back", () => {
  const { file, edit, handlers, put, at, backs } = place({ "x.json": null });
  file.load();
  edit("set", (data) => file.save(data));
  put("x.json", text(1, 2));
  assert.throws(() => handlers.set({ items: [9] }), { code: "file-unreadable" });
  assert.equal(at("x.json"), text(1, 2));
  assert.equal(backs.length, 1);
  handlers.set({ items: [1, 2, 9] });
  assert.equal(at("x.json"), text(1, 2, 9));
});

test("a method says itself whether it replaces everything", () => {
  const { file, edit, handlers, put, at, block } = place({ "x.json": null });
  file.load();
  edit("sample", () => file.save({ items: [0] }), { whole: true });
  edit("add", ({ days }) => file.save({ items: days }), { whole: false });
  put("x.json", text(1, 2));
  assert.throws(() => handlers.sample(), { code: "file-unreadable" });
  assert.equal(at("x.json"), text(1, 2));
  block("x.json");
  file.load();
  put("x.json", text(1, 2));
  handlers.add({ days: [5] });
  assert.equal(at("x.json"), text(5));
});

test("only a refused or failed save has words of its own to show", () => {
  assert.equal(refusalText(refusedWrite("en")), refusedWrite("en").message);
  assert.match(refusalText({ code: "file-not-saved", message: "This change was not saved" }), /not saved/);
  assert.equal(refusalText(Object.assign(new Error("plugin.call got no answer in 10000 ms"), { code: "timeout" })), null);
  assert.equal(refusalText(undefined), null);
});

test("a light save leaves the backup alone", () => {
  const { file, at } = place();
  file.load();
  file.save({ items: [1] });
  file.saveLight({ items: [2] });
  assert.equal(at("x.json"), text(2));
  assert.equal(at("x.json.bak"), text(1));
});

test("saves that wait for a pause write the last one, and tell everyone when it fails", async () => {
  const { file, at, names, block, timers } = place();
  file.load();
  const saves = [file.saveSoon({ items: [1] }), file.saveSoon({ items: [2] })];
  assert.deepEqual(timers.later.map((timer) => timer.ms), [LONGEST_WAIT_MS, SETTLE_MS]);
  assert.deepEqual(names(), []);
  timers.later[1].run();
  await Promise.all(saves);
  assert.equal(timers.later.length, 0);
  assert.equal(at("x.json"), text(2));
  block("x.json");
  const refused = [file.saveSoon({ items: [3] }), file.saveSoon({ items: [4] })];
  file.flush();
  for (const save of refused) await assert.rejects(save, { code: "file-unreadable" });
});

test("saves that keep coming are written once the longest wait is over", async () => {
  const { file, at, timers } = place();
  file.load();
  const saves = [1, 2, 3].map((item) => file.saveSoon({ items: [item] }));
  timers.later.find((timer) => timer.ms === LONGEST_WAIT_MS).run();
  await Promise.all(saves);
  assert.equal(at("x.json"), text(3));
  assert.equal(timers.later.length, 0);
});

test("alarms that rang from the backup do not ring again after the file is back", () => {
  const alarm = (id, lastFiredMinute) => ({ id, lastFiredMinute, enabled: true, days: [] });
  const stored = { alarms: [alarm("a", "2026-12-23 07:00"), alarm("b", null)], snoozes: [], settings: {}, lastSeenAt: 1 };
  const next = { alarms: [alarm("a", "2026-12-22 07:00"), alarm("b", "2026-12-22 08:00"), alarm("c", null)], snoozes: [], settings: {}, lastSeenAt: 2 };
  assert.deepEqual(mergeRung(stored, next).map((item) => item.id), ["a"]);
  assert.deepEqual(stored.alarms.map((item) => item.lastFiredMinute), ["2026-12-23 07:00", "2026-12-22 08:00", null]);
});

test("dates already announced today are not announced again after the file is back", () => {
  const at = new Date(2026, 11, 23, 10).getTime();
  const saved = { day: "2026-12-23", ids: ["b"] };
  assert.deepEqual(mergeReminded({ day: "2026-12-23", ids: ["a"] }, saved, at), { day: "2026-12-23", ids: ["b", "a"] });
  assert.deepEqual(mergeReminded({ day: "2026-12-22", ids: ["a"] }, saved, at), saved);
});
