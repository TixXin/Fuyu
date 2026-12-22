import assert from "node:assert/strict";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { contentPrint } from "../../../src/desktop/ui/features/actions/host/gate.mjs";
import { open, until } from "./actionsHostKit.mjs";

const SURFACES = ["clipboard", "selection", "search"];
const TYPE_INPUT = { format: 1, id: "local/typein01", title: "Type my text", accepts: { input: "text" }, keybinding: "Ctrl+Alt+Y", surfaces: SURFACES, steps: [{ type: "paste", text: "{{input}}" }] };
const RUNNER = { format: 1, id: "local/runner01", title: "Run it", accepts: { input: "text" }, keybinding: "Ctrl+Alt+J", surfaces: SURFACES, steps: [{ type: "run", program: "fuyu-no-such-program", args: ["{{input}}"] }] };

const TYPE_IT = { format: 1, id: "local/typeit01", title: "Type it", accepts: { input: "none" }, keybinding: "Ctrl+Alt+K", steps: [{ type: "paste", text: "hello" }] };

const itemOf = (text) => ({ id: "c-1", kind: "text", text, masked: false });
const commandParams = (id, text) => ({ plugin: "actions", command: `text:${id}`, args: { text, origin: "user", fromPlugin: false } });

const ENTRIES = {
  clipboard: { service: "clipboard.actions/v1", params: (id, text) => ({ id: `action:${id}`, item: itemOf(text) }) },
  "clipboard with a selection": { service: "clipboard.actions/v1", params: (id, text) => ({ id: `action:${id}`, item: itemOf(text), surface: "selection" }) },
  selection: { service: "text-actions/v1", params: (id, text) => ({ id: `action:${id}`, text }) },
  search: { service: "search/v1", params: (id, text) => ({ source: "actions", id, text }) },
  "action command": { service: "commands/v1", params: commandParams },
};

async function openEntries(doc, options = {}) {
  const typed = [];
  const events = [];
  const opened = await open({ [`${doc.id.replace("/", "~")}.fuyu-action.json`]: JSON.stringify(doc) }, {
    ...options,
    methods: { "clipboard.pasteText": (params) => void typed.push(params.text) ?? {} },
  });
  await until(async () => (await opened.actions.list({})).actions.length === 1);
  opened.pluginActions.on("run", (event) => void events.push(event));
  const settled = () => until(() => events.find((event) => event.state !== "running"));
  const calling = (start) => async (service, params) => {
    events.length = 0;
    await start(service, params).catch(() => null);
    return settled();
  };
  const hub = opened.host.serviceHub;
  await until(async () => {
    const found = await hub.callFromWindow({ service: "search/v1", method: "catalog", params: { locale: "en" } }, "island");
    return found.items.some((item) => item.id === doc.id || item.id.endsWith(`:${doc.id}`));
  });
  return {
    ...opened,
    typed,
    asPlugin: calling((service, params) => hub.invoke(service, "run", params, { plugin: "@ann/market" })),
    asUser: calling((service, params) => hub.callFromWindow({ service, method: "run", params }, "island")),
    run: (start) => calling(start)(),
  };
}

test("clipboard, selection, search and command entries ask when a plugin brings its own text, and run at once for the user", async () => {
  const { typed, asPlugin, asUser } = await openEntries(TYPE_INPUT);
  for (const [name, { service, params }] of Object.entries(ENTRIES)) {
    typed.length = 0;
    const asked = await asPlugin(service, params(TYPE_INPUT.id, "theirs"));
    assert.equal(asked?.state, "needs-confirm", `${name}: a plugin's text needs a yes`);
    assert.equal(asked.result.confirm.reason, "typing");
    assert.deepEqual(typed, [], `${name}: nothing was typed`);
    const done = await asUser(service, params(TYPE_INPUT.id, "mine"));
    assert.equal(done?.state, "done", `${name}: the user is not asked`);
    assert.deepEqual(typed, ["mine"]);
  }
});

test("an action the user said always to run still asks when a plugin starts it through another entry", async () => {
  const trust = { risk: "high", content: contentPrint(RUNNER), domains: [], plugins: [], ai: false, always: true };
  const { asPlugin, asUser } = await openEntries(RUNNER, {
    prepare: (dataDir) => {
      mkdirSync(join(dataDir, "actions"), { recursive: true });
      writeFileSync(join(dataDir, "actions", "state.json"), JSON.stringify({ version: 1, confirmed: { [RUNNER.id]: trust }, params: {} }));
    },
  });
  for (const [name, { service, params }] of Object.entries(ENTRIES)) {
    const asked = await asPlugin(service, params(RUNNER.id, "x"));
    assert.equal(asked?.state, "needs-confirm", name);
    assert.equal(asked.result.confirm.reason, "command");
    assert.equal((await asUser(service, params(RUNNER.id, "x")))?.state, "failed", `${name}: the user's own click goes straight to the program, which does not exist here`);
  }
});

test("a call without any mark counts as a plugin's, and the global shortcut counts as the user's", async () => {
  const { host, rust, typed, run } = await openEntries(TYPE_INPUT);
  const unmarked = await run(() => host.commands.run(commandParams(TYPE_INPUT.id, "unmarked")));
  assert.equal(unmarked?.state, "needs-confirm");
  assert.deepEqual(typed, []);
  const pressed = await run(() => rust.call("hotkey", { pluginId: "actions", command: `text:${TYPE_INPUT.id}`, args: { text: "pressed" } }));
  assert.equal(pressed?.state, "done");
  assert.deepEqual(typed, ["pressed"]);
});

test("the mark survives a built-in service that runs the action's command for its caller", async () => {
  const { typed, asPlugin, asUser } = await openEntries(TYPE_IT);
  const viaSearch = { source: "commands", id: `actions#run:${TYPE_IT.id}`, text: "" };
  assert.equal((await asPlugin("search/v1", viaSearch))?.state, "needs-confirm");
  assert.deepEqual(typed, []);
  assert.equal((await asUser("search/v1", viaSearch))?.state, "done");
  assert.deepEqual(typed, ["hello"]);
});
