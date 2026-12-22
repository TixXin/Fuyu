import assert from "node:assert/strict";
import { test } from "node:test";
import { reconcileMirror as reconcileHostMirror } from "../../../src/desktop/ui/features/actions/host/mirror.mjs";
import { fingerprint, normalizeMirrorLocal, parseMirror, reconcileMirror } from "../../../src/desktop/ui/features/actions/mirror.ts";
import { createMirrorSync } from "../../../src/desktop/ui/features/actions/mirrorSync.ts";
import { ACTIONS_KEY, ACTIONS_LOCAL_KEY } from "../../../src/desktop/ui/features/actions/storage.ts";
import { BACKUP_KEYS } from "../../../src/desktop/ui/lib/settings-backup/backup.ts";

const doc = (id, title = id) => ({ format: 1, id, title, steps: [{ type: "copy", text: title }] });
const seenOf = (...docs) => ({ seen: Object.fromEntries(docs.map((item) => [item.id, fingerprint(item)])) });
const mirrorOf = (...docs) => docs.map((item) => ({ id: item.id, doc: item }));

function device({ host = [], mirror = [], seen = { seen: {} }, unknown = new Set(), failSave = false } = {}) {
  const files = new Map(host.map((item) => [item.id, item]));
  const state = { mirror, seen, saves: [], removes: [] };
  const sync = createMirrorSync({
    list: async () => ({ docs: [...files.values()], unknown }),
    save: async (item) => {
      if (failSave) throw new Error("disk full");
      state.saves.push(item.id);
      files.set(item.id, item);
    },
    remove: async (id) => {
      state.removes.push(id);
      files.delete(id);
    },
    loadMirror: () => state.mirror,
    saveMirror: (items) => void (state.mirror = [...items]),
    loadLocal: () => state.seen,
    saveLocal: (local) => void (state.seen = local),
  });
  return { files, state, sync };
}

test("an action made or edited on one computer reaches another through the synced copy, and a deletion follows it", async () => {
  const a = device({ host: [doc("local/aaaaaaaa")] });
  await a.sync.run();
  assert.deepEqual(a.state.mirror, mirrorOf(doc("local/aaaaaaaa")));

  const b = device({ host: [doc("local/bbbbbbbb")], mirror: a.state.mirror });
  await b.sync.run();
  assert.deepEqual(b.state.saves, ["local/aaaaaaaa"]);
  assert.deepEqual([...b.files.keys()].sort(), ["local/aaaaaaaa", "local/bbbbbbbb"]);

  a.files.set("local/aaaaaaaa", doc("local/aaaaaaaa", "edited"));
  a.state.mirror = b.state.mirror;
  await a.sync.run();
  assert.deepEqual(a.state.saves, ["local/bbbbbbbb"]);
  assert.equal(a.state.mirror.find((item) => item.id === "local/aaaaaaaa").doc.title, "edited", "the computer's own edit wins over the copy it has not taken in yet");

  b.state.mirror = a.state.mirror;
  await b.sync.run();
  assert.equal(b.files.get("local/aaaaaaaa").title, "edited");

  b.files.delete("local/bbbbbbbb");
  await b.sync.run();
  a.state.mirror = b.state.mirror;
  await a.sync.run();
  assert.deepEqual(a.state.removes, ["local/bbbbbbbb"]);
  assert.deepEqual([...a.files.keys()], ["local/aaaaaaaa"]);
});

test("a file that could not be read is never taken as deleted, and a failed write is tried again next time", async () => {
  const kept = doc("local/cccccccc");
  const plan = reconcileMirror([], mirrorOf(kept), seenOf(kept), new Set(["local/cccccccc"]));
  assert.deepEqual(plan.remove, []);
  assert.deepEqual(plan.save, []);
  assert.deepEqual(plan.mirror, mirrorOf(kept));

  const broken = device({ mirror: mirrorOf(doc("local/dddddddd")), failSave: true });
  await broken.sync.run();
  assert.deepEqual(broken.files.size, 0);
  assert.deepEqual(broken.state.seen, { seen: {} }, "a save that failed is not marked as seen");
  assert.deepEqual(broken.state.mirror, mirrorOf(doc("local/dddddddd")), "the synced copy keeps the action it could not write yet");
  const plan2 = reconcileMirror([], broken.state.mirror, broken.state.seen);
  assert.deepEqual(plan2.save.map((item) => item.id), ["local/dddddddd"]);
});

test("a run with nothing to change writes nothing, and bad stored values read as empty", async () => {
  const one = doc("local/eeeeeeee");
  const plan = reconcileMirror([one], mirrorOf({ ...one, title: one.title }), seenOf(one));
  assert.deepEqual([plan.mirrorChanged, plan.seenChanged, plan.save, plan.remove], [false, false, [], []]);
  assert.equal(fingerprint({ b: 1, a: [1, { d: 2, c: 3 }] }), fingerprint({ a: [1, { c: 3, d: 2 }], b: 1 }));
  assert.deepEqual(parseMirror("not json"), []);
  assert.deepEqual(parseMirror(JSON.stringify([{ id: "x", doc: { id: "y" } }, { id: "z", doc: { id: "z" } }, { id: "z", doc: { id: "z" } }])), [{ id: "z", doc: { id: "z" } }]);
  assert.deepEqual(normalizeMirrorLocal({ seen: { a: "1", b: 2 } }), { seen: { a: "1" } });
});

test("settings backup and sync carry the actions but not this computer's own bookkeeping", () => {
  assert.ok(BACKUP_KEYS.includes(ACTIONS_KEY));
  assert.ok(!BACKUP_KEYS.includes(ACTIONS_LOCAL_KEY));
});

test("a damaged file keeps its action whatever the letter case of its name", () => {
  const kept = doc("local/note0001");
  for (const reconcile of [reconcileMirror, reconcileHostMirror]) {
    const synced = reconcile([], mirrorOf(kept), seenOf(kept), new Set(["Local/Note0001"]));
    assert.deepEqual([synced.save, synced.remove], [[], []]);
    const fresh = reconcile([], mirrorOf(kept), { seen: {} }, new Set(["Local/Note0001"]));
    assert.deepEqual([fresh.save, fresh.remove], [[], []]);
  }
});
