import assert from "node:assert/strict";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { contentPrint } from "../../../src/desktop/ui/features/actions/host/gate.mjs";
import { LOOKUP, agree, open, until } from "./actionsHostKit.mjs";

test("a plugin cannot vouch for a run, change secrets or switches, or claim an action came from the market; what it saves asks again", async () => {
  const { actions, pluginActions, fetched } = await open();
  await actions.save({ doc: LOOKUP });
  await actions.setSecret({ id: LOOKUP.id, name: "token", value: "t" });
  const asked = await pluginActions.run({ id: LOOKUP.id, input: "x", confirmed: true, surface: "settings" });
  assert.equal(asked.state, "needs-confirm", "a plugin saying confirmed does not count");
  assert.equal(fetched.length, 0);
  for (const [method, params] of [
    ["setSecret", { id: LOOKUP.id, name: "token", value: "y" }],
    ["removeSecret", { id: LOOKUP.id, name: "token" }],
    ["setEnabled", { id: LOOKUP.id, enabled: false }],
    ["setRevoked", { id: LOOKUP.id, revoked: null }],
    ["saveSchedule", { schedule: {} }],
  ]) {
    await assert.rejects(pluginActions[method](params), (error) => error.code === "forbidden", method);
  }
  await assert.rejects(pluginActions.remove({ id: LOOKUP.id }), { code: "not-owner" });
  await assert.rejects(pluginActions.save({ doc: LOOKUP, from: "market" }), (error) => error.code === "forbidden");

  assert.equal((await agree(actions, { id: LOOKUP.id, input: "x" }, "always")).state, "done");
  assert.equal((await pluginActions.run({ id: LOOKUP.id, input: "x" })).state, "done", "an action the user confirmed runs for a plugin while it stays the same");
  const own = { ...LOOKUP, id: "local/lookup02" };
  await pluginActions.save({ doc: own });
  await actions.setSecret({ id: own.id, name: "token", value: "t" });
  assert.equal((await agree(actions, { id: own.id, input: "x" }, "always")).state, "done");
  const swapped = { ...own, steps: [{ ...LOOKUP.steps[0], headers: { Authorization: "Bearer {{secret.token}}", "X-Copy": "{{secret.token}}" } }] };
  await pluginActions.save({ doc: swapped });
  assert.equal((await pluginActions.run({ id: own.id, input: "x", confirmed: true })).state, "needs-confirm", "an action a plugin rewrote asks the user again");
});

test("a confirmation is bound to the action's steps: an edit asks again, an older confirmation without a fingerprint is kept and stamped", async () => {
  const { actions, actionsDir } = await open();
  const stateFile = join(actionsDir, "..", "state.json");
  const stateOf = () => JSON.parse(readFileSync(stateFile, "utf8"));
  await actions.save({ doc: LOOKUP });
  await actions.setSecret({ id: LOOKUP.id, name: "token", value: "t" });
  assert.equal((await agree(actions, { id: LOOKUP.id, input: "x" })).state, "done");
  assert.match(stateOf().confirmed[LOOKUP.id].content, /^sha256:[0-9a-f]{64}$/);

  const query = { ...LOOKUP, steps: [{ ...LOOKUP.steps[0], url: "https://api.example.com/other?s={{input|url}}" }] };
  await actions.save({ doc: query });
  assert.equal((await actions.run({ id: LOOKUP.id, input: "x" })).confirm?.reason, "changed", "the same site with other steps asks again");
  await actions.save({ doc: { ...query, title: "Renamed" } });
  assert.equal((await agree(actions, { id: LOOKUP.id, input: "x" })).state, "done");
  assert.equal((await actions.run({ id: LOOKUP.id, input: "x" })).state, "done", "a new title alone does not ask again");

  const legacy = stateOf();
  delete legacy.confirmed[LOOKUP.id].content;
  const fresh = await open({ "local~lookup01.fuyu-action.json": JSON.stringify(query) }, {
    prepare: (dataDir) => {
      mkdirSync(join(dataDir, "actions"), { recursive: true });
      writeFileSync(join(dataDir, "actions", "state.json"), JSON.stringify(legacy));
    },
  });
  await fresh.actions.setSecret({ id: LOOKUP.id, name: "token", value: "t" });
  assert.equal((await fresh.actions.run({ id: LOOKUP.id, input: "x" })).state, "done", "a confirmation saved before this change still counts");
  assert.match(JSON.parse(readFileSync(join(fresh.actionsDir, "..", "state.json"), "utf8")).confirmed[LOOKUP.id].content, /^sha256:/);
});

test("a plugin never starts a program without the island asking, even for an action the user said always to run", async () => {
  const RUNNER = { format: 1, id: "local/runner01", title: "Run git", accepts: { input: "none" }, steps: [{ type: "run", program: "git", args: ["--version"] }] };
  const trust = { risk: "high", content: contentPrint(RUNNER), domains: [], plugins: [], ai: false, always: true };
  const { actions, pluginActions } = await open({ "local~runner01.fuyu-action.json": JSON.stringify(RUNNER) }, {
    prepare: (dataDir) => {
      mkdirSync(join(dataDir, "actions"), { recursive: true });
      writeFileSync(join(dataDir, "actions", "state.json"), JSON.stringify({ version: 1, confirmed: { [RUNNER.id]: trust }, params: {} }));
    },
  });
  await until(async () => (await actions.list({})).actions.length > 0);
  const asked = await pluginActions.run({ id: RUNNER.id, confirmed: "always" });
  assert.equal(asked.state, "needs-confirm");
  assert.equal(asked.confirm.reason, "command");
  assert.deepEqual(asked.confirm.commands.length, 1);
});

const TYPE_IT = { format: 1, id: "local/typeit01", title: "Type it", accepts: { input: "none" }, steps: [{ type: "paste", text: "hello", enter: true }] };
const TYPE_INPUT = { ...TYPE_IT, id: "local/typein01", title: "Type my text", accepts: { input: "text" }, steps: [{ type: "paste", text: "{{input}}" }] };

async function openTyping() {
  const typed = [];
  const opened = await open({}, { methods: { "clipboard.pasteText": (params) => void typed.push(params) ?? {} } });
  return { ...opened, typed };
}

test("a yes only covers what the confirmation showed: other steps, another input or no fingerprint ask again", async () => {
  const { actions, pluginActions, fetched } = await open();
  await pluginActions.save({ doc: LOOKUP });
  await actions.setSecret({ id: LOOKUP.id, name: "token", value: "t" });
  const asked = await pluginActions.run({ id: LOOKUP.id, input: "x" });
  assert.equal(asked.state, "needs-confirm");
  await pluginActions.save({ doc: { ...LOOKUP, steps: [{ ...LOOKUP.steps[0], url: "https://other.example.org/q?s={{input|url}}" }] } });
  const answered = await actions.run({ id: LOOKUP.id, input: "x", confirmed: "always", content: asked.confirm.content });
  assert.equal(answered.state, "needs-confirm", "the action was saved again after the confirmation was shown");
  assert.equal(fetched.length, 0);
  assert.equal((await actions.run({ id: LOOKUP.id, input: "y", confirmed: true, content: answered.confirm.content })).state, "needs-confirm", "the yes was for another input");
  assert.equal((await actions.run({ id: LOOKUP.id, input: "x", confirmed: true })).state, "needs-confirm", "a yes that does not say what it saw does not count");
  assert.equal(fetched.length, 0);
  assert.equal((await actions.run({ id: LOOKUP.id, input: "x", confirmed: true, content: answered.confirm.content })).state, "done");
  assert.equal(new URL(fetched[0].url).host, "other.example.org");
});

test("an action that types into the active window asks first when a plugin saved it, whoever starts it", async () => {
  const { actions, pluginActions, typed, actionsDir } = await openTyping();
  await pluginActions.save({ doc: TYPE_IT });
  const asked = await pluginActions.run({ id: TYPE_IT.id });
  assert.equal(asked.state, "needs-confirm");
  assert.equal(asked.confirm.reason, "typing");
  assert.deepEqual(asked.confirm.typed, ["hello"]);
  assert.equal((await actions.run({ id: TYPE_IT.id, surface: "hotkey" })).state, "needs-confirm", "starting it from another entry asks too");
  await actions.save({ doc: { ...TYPE_IT, title: "Renamed" } });
  assert.equal((await actions.run({ id: TYPE_IT.id })).state, "needs-confirm", "a new title does not make it the user's own");
  assert.equal(typed.length, 0);
  const saved = JSON.parse(readFileSync(join(actionsDir, "..", "state.json"), "utf8"));
  assert.deepEqual(saved.pluginSaved, { [TYPE_IT.id]: true });
  assert.equal((await agree(actions, { id: TYPE_IT.id })).state, "done");
  assert.equal((await pluginActions.run({ id: TYPE_IT.id })).state, "done", "the same text the user agreed to does not ask again");
  assert.deepEqual(typed.map(({ text, enter }) => ({ text, enter })), [{ text: "hello", enter: true }, { text: "hello", enter: true }]);
  await pluginActions.save({ doc: { ...TYPE_IT, steps: [{ type: "paste", text: "bye" }] } });
  assert.equal((await pluginActions.run({ id: TYPE_IT.id })).state, "needs-confirm", "other text asks again");
  await actions.remove({ id: TYPE_IT.id });
  assert.equal(JSON.parse(readFileSync(join(actionsDir, "..", "state.json"), "utf8")).pluginSaved[TYPE_IT.id], undefined);
});

test("the user's own typing action runs without asking, but a plugin that starts it with its own text asks every time", async () => {
  const { actions, pluginActions, typed } = await openTyping();
  await actions.save({ doc: TYPE_INPUT });
  assert.equal((await actions.run({ id: TYPE_INPUT.id, input: "mine", surface: "hotkey" })).state, "done");
  assert.equal(typed.length, 1);
  const first = await pluginActions.run({ id: TYPE_INPUT.id, input: "theirs" });
  assert.equal(first.state, "needs-confirm");
  assert.deepEqual(first.confirm.typed, ["theirs"]);
  assert.equal((await actions.run({ id: TYPE_INPUT.id, input: "theirs", surface: "island", confirmed: true, content: first.confirm.content })).state, "done");
  assert.equal((await pluginActions.run({ id: TYPE_INPUT.id, input: "something else" })).state, "needs-confirm");
  assert.equal((await actions.run({ id: TYPE_INPUT.id, input: "mine again" })).state, "done", "the user's own runs stay as they were");
  assert.deepEqual(typed.map((item) => item.text), ["mine", "theirs", "mine again"]);
});
