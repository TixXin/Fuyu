import assert from "node:assert/strict";
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { LOOKUP, open } from "./actionsHostKit.mjs";

const NOTE = { format: 1, id: "local/note0001", title: "Note", accepts: { input: "none" }, steps: [{ type: "show", text: "one" }] };
const TYPE_IT = { format: 1, id: "local/typeit01", title: "Type it", accepts: { input: "none" }, steps: [{ type: "paste", text: "hello" }] };
const edited = (doc, text) => ({ ...doc, steps: [{ ...doc.steps[0], text }] });
const fileOf = (doc) => `${doc.id.replace("/", "~")}.fuyu-action.json`;

async function openPlugins(files, options) {
  const opened = await open(files, options);
  await opened.actions.list({});
  const as = (plugin) => (method, params) => opened.host.serviceHub.invoke("actions/v1", method, params, { plugin });
  const onDisk = (doc) => JSON.parse(readFileSync(join(opened.actionsDir, fileOf(doc)), "utf8"));
  const state = () => JSON.parse(readFileSync(join(opened.actionsDir, "..", "state.json"), "utf8"));
  return { ...opened, ann: as("@ann/one"), bob: as("@bob/two"), onDisk, state };
}

test("a plugin changes and removes only the actions it made itself", async () => {
  const { actions, ann, bob, onDisk, state } = await openPlugins();
  await actions.save({ doc: NOTE });
  await assert.rejects(ann("save", { doc: edited(NOTE, "two") }), { code: "not-owner" });
  await assert.rejects(ann("save", { doc: { ...NOTE, title: "Other name" } }), { code: "not-owner" }, "a new title is a change too");
  await assert.rejects(ann("remove", { id: NOTE.id }), { code: "not-owner" });
  assert.deepEqual(onDisk(NOTE), NOTE);

  await ann("save", { doc: TYPE_IT });
  assert.equal(state().owners[TYPE_IT.id].plugin, "@ann/one");
  await assert.rejects(bob("save", { doc: edited(TYPE_IT, "bob") }), { code: "not-owner" });
  await assert.rejects(bob("remove", { id: TYPE_IT.id }), { code: "not-owner" });
  await ann("save", { doc: edited(TYPE_IT, "bye") });
  assert.equal(onDisk(TYPE_IT).steps[0].text, "bye");
  assert.deepEqual(await ann("remove", { id: TYPE_IT.id }), { removed: true });
  assert.equal(state().owners[TYPE_IT.id], undefined);
  await assert.rejects(ann("remove", { id: "local/nothing1" }), { code: "not-found" });
  await bob("save", { doc: TYPE_IT });
  assert.equal(state().owners[TYPE_IT.id].plugin, "@bob/two", "the id is free again once it is removed");
});

test("an action the user edits becomes the user's, and older data without an owner is the user's too", async () => {
  const { actions, ann, state } = await openPlugins({ [fileOf(NOTE)]: JSON.stringify(NOTE), "local~damaged1.fuyu-action.json": "{ nope" }, {
    prepare: (dataDir) => {
      mkdirSync(join(dataDir, "actions"), { recursive: true });
      writeFileSync(join(dataDir, "actions", "state.json"), JSON.stringify({ version: 1, confirmed: {}, params: {}, pluginSaved: { [NOTE.id]: true } }));
    },
  });
  await assert.rejects(ann("save", { doc: edited(NOTE, "two") }), { code: "not-owner" });
  await assert.rejects(ann("save", { doc: { ...NOTE, id: "local/damaged1" } }), { code: "not-owner" }, "a file that does not load is still the user's");
  await ann("save", { doc: TYPE_IT });
  await actions.save({ doc: edited(TYPE_IT, "mine") });
  assert.equal(state().owners[TYPE_IT.id], undefined);
  await assert.rejects(ann("save", { doc: TYPE_IT }), { code: "not-owner" });
});

test("two saves of one new id at the same time leave it to the first one", async () => {
  const { ann, bob, onDisk, actionsDir } = await openPlugins();
  const [first, second] = await Promise.allSettled([ann("save", { doc: NOTE }), bob("save", { doc: edited(NOTE, "two") })]);
  assert.equal(first.status, "fulfilled");
  assert.equal(second.reason?.code, "not-owner");
  assert.deepEqual(onDisk(NOTE), NOTE);
  assert.deepEqual(readdirSync(actionsDir), [fileOf(NOTE)]);
});

test("the confirmation names the plugin behind content the user has not agreed to yet", async () => {
  const { actions, ann } = await openPlugins();
  await ann("save", { doc: TYPE_IT });
  const made = await actions.run({ id: TYPE_IT.id });
  assert.deepEqual(made.confirm.by, { plugin: "@ann/one", name: null, changed: false });
  assert.notEqual((await actions.run({ id: TYPE_IT.id, confirmed: true, content: made.confirm.content })).state, "needs-confirm");
  await ann("save", { doc: edited(TYPE_IT, "bye") });
  const changed = await actions.run({ id: TYPE_IT.id });
  assert.deepEqual(changed.confirm.by, { plugin: "@ann/one", name: null, changed: true });
  await actions.save({ doc: edited(TYPE_IT, "mine") });
  assert.equal((await ann("run", { id: TYPE_IT.id })).confirm?.by, undefined, "the user's own content names nobody");
});

test("a damaged file stays the user's whatever the letter case of its name, until the user removes it", async () => {
  const { actions, ann, actionsDir } = await openPlugins({ "Local~Note0001.fuyu-action.json": "{ nope", "local~typeit01.FUYU-ACTION.JSON": "{ nope" });
  await assert.rejects(ann("save", { doc: NOTE }), { code: "not-owner" });
  await assert.rejects(ann("save", { doc: TYPE_IT }), { code: "not-owner" });
  assert.equal(readFileSync(join(actionsDir, "Local~Note0001.fuyu-action.json"), "utf8"), "{ nope");
  assert.deepEqual(await actions.remove({ id: "local/Note0001" }), { removed: true });
  assert.deepEqual((await actions.list({})).broken.map((item) => item.id), ["local/typeit01"]);
  await ann("save", { doc: NOTE });
});

test("content a plugin rewrote is not announced as a first run", async () => {
  const { ann } = await openPlugins();
  await ann("save", { doc: LOOKUP });
  await ann("save", { doc: { ...LOOKUP, params: [], steps: [{ type: "http", method: "GET", url: "https://other.example/data" }] } });
  const asked = await ann("run", { id: LOOKUP.id, input: "x" });
  assert.equal(asked.confirm.by.changed, true);
  assert.equal(asked.confirm.reason, "changed");
});
