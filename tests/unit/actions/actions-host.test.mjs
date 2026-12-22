import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { actionsV1, clipboardActionsV1, commandsV1 } from "@fuyu/plugin-services";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";
import { contentPrint } from "../../../src/desktop/ui/features/actions/host/gate.mjs";
import { fingerprint } from "../../../src/desktop/ui/features/actions/host/mirror.mjs";
import { ACTION_TIMEOUT_MS } from "../../../src/desktop/ui/features/actions/host/runner.mjs";
import { secretKey } from "../../../src/desktop/ui/features/actions/host/secrets.mjs";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));
const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function until(check, ms = 3000) {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline) {
    const value = await check();
    if (value) return value;
    await sleep(10);
  }
  return check();
}

function fakeRust(extra = {}) {
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const vault = new Map();
  const methods = {
    ...extra,
    "pluginKernel.secretList": ({ plugin }) => ({ names: [...vault.keys()].filter((key) => key.startsWith(`${plugin}:`)).map((key) => key.slice(plugin.length + 1)) }),
    "pluginKernel.secretGet": ({ plugin, name }) => ({ value: vault.get(`${plugin}:${name}`) ?? null }),
    "pluginKernel.secretSet": ({ plugin, name, value }) => void vault.set(`${plugin}:${name}`, value) ?? {},
    "pluginKernel.secretRemove": ({ plugin, name }) => ({ removed: vault.delete(`${plugin}:${name}`) }),
    "clipboard.copyText": () => ({ ok: true }),
  };
  const write = (message) => toHost.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  createInterface({ input: fromHost }).on("line", async (line) => {
    const message = JSON.parse(line);
    if (message.id === undefined) return;
    const method = methods[message.method];
    if (!method) return write({ id: message.id, result: null });
    write({ id: message.id, result: (await method(message.params)) ?? {} });
  });
  return { rpc: connect({ input: toHost, write: (text) => fromHost.write(text) }), vault };
}

async function open(files = {}, { prepare = () => undefined, methods = {} } = {}) {
  const dir = mkdtempSync(join(tmpdir(), "actions-host-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  const dataDir = join(dir, "data");
  const actionsDir = join(dataDir, "actions", "actions");
  if (Object.keys(files).length > 0) {
    mkdirSync(actionsDir, { recursive: true });
    for (const [name, text] of Object.entries(files)) writeFileSync(join(actionsDir, name), text);
  }
  prepare(dataDir);
  const rust = fakeRust(methods);
  const fetched = [];
  const fetchImpl = async (url, init) => {
    fetched.push({ url: String(url), headers: new Headers(init?.headers) });
    return new Response(JSON.stringify({ answer: 42 }), { headers: { "content-type": "application/json" } });
  };
  const host = await startHost({ dir, dataDir, builtins: BUILTINS, rpc: rust.rpc, fetchImpl });
  cleanup.push(() => host.stop());
  await host.settle();
  let actions;
  let clip;
  let commands;
  await host.ctx.plugin({
    name: "caller",
    apply: (ctx) => {
      actions = ctx.services.get(actionsV1);
      clip = ctx.services.get(clipboardActionsV1);
      commands = ctx.services.get(commandsV1);
    },
  });
  const windowActions = new Proxy({}, { get: (_, method) => (params) => host.serviceHub.callFromWindow({ service: "actions/v1", method, params }, "settings") });
  return { host, rust, actions: windowActions, pluginActions: actions, clip, commands, actionsDir, fetched };
}

const SHOUT = {
  format: 1,
  id: "local/shout001",
  title: { "zh-CN": "大写", en: "Shout" },
  accepts: { input: "text", match: { regex: "^[a-z ]+$" } },
  surfaces: ["clipboard", "hotkey"],
  keybinding: "Ctrl+Alt+U",
  steps: [
    { id: "up", type: "transform", op: "upper", text: "{{input}}" },
    { type: "show", text: { "zh-CN": "结果 {{steps.up}}", en: "Got {{steps.up}}" } },
  ],
};

const LOOKUP = {
  format: 1,
  id: "local/lookup01",
  title: "Lookup",
  accepts: { input: "text" },
  surfaces: ["clipboard"],
  steps: [{ type: "http", method: "GET", url: "https://api.example.com/q?s={{input|url}}", headers: { Authorization: "Bearer {{secret.token}}" } }],
};

test("an actions folder that cannot be read leaves the synced list alone, so other computers do not delete their actions", async () => {
  const mirrored = JSON.stringify([{ id: SHOUT.id, doc: SHOUT }]);
  const writes = [];
  const { actions } = await open({}, {
    prepare: (dataDir) => {
      mkdirSync(join(dataDir, "actions"), { recursive: true });
      writeFileSync(join(dataDir, "actions", "actions"), "a file where the folder should be");
      writeFileSync(join(dataDir, "actions", "mirror-local.json"), JSON.stringify({ seen: { [SHOUT.id]: fingerprint(SHOUT) } }));
    },
    methods: {
      "settings.readKey": () => ({ value: mirrored }),
      "settings.writeKey": ({ after }) => {
        writes.push(after);
        return { value: after };
      },
    },
  });
  assert.deepEqual((await actions.list({})).actions, []);
  await until(() => writes.length > 0, 1000);
  assert.deepEqual(writes, [], "a list that could not be read is not a list of nothing");
});

test("saving checks the file first, writes it under the plugin's data folder and shows it in clipboard Ctrl+K and as a shortcut command", async () => {
  const { host, actions, pluginActions, clip, commands, actionsDir } = await open({ "bad.fuyu-action.json": "{ nope" });
  assert.equal(host.status().find((plugin) => plugin.id === "actions")?.state, "running");

  await assert.rejects(actions.save({ doc: { ...SHOUT, steps: [] } }), (error) => error.code === "invalid" && Array.isArray(error.data?.errors));
  assert.deepEqual(await actions.list({}).then((list) => list.actions), []);

  const saved = await actions.save({ doc: SHOUT });
  assert.equal(saved.id, SHOUT.id);
  assert.equal(saved.command, "text:local/shout001");
  assert.ok(readdirSync(actionsDir).includes("local~shout001.fuyu-action.json"));
  assert.deepEqual(JSON.parse(readFileSync(join(actionsDir, "local~shout001.fuyu-action.json"), "utf8")).steps, SHOUT.steps);
  const listed = await actions.list({});
  assert.deepEqual(listed.actions.map((entry) => entry.id), [SHOUT.id]);
  assert.equal(listed.broken.length, 1);
  assert.equal(listed.broken[0].file, "bad.fuyu-action.json");

  const item = { id: "c-1", kind: "text", text: "hello there", masked: false };
  const shown = await until(async () => (await clip.actions({ item, locale: "en" })).actions.find((entry) => entry.id === "action:local/shout001"));
  assert.equal(shown.label, "Shout");
  assert.deepEqual((await clip.actions({ item: { ...item, text: "Hello 42" } })).actions.filter((entry) => entry.id.startsWith("action:")), [], "the declared match keeps it away from text that does not fit");
  assert.deepEqual((await clip.actions({ item: { ...item, masked: true } })).actions.filter((entry) => entry.id.startsWith("action:")), [], "masked items never reach an action");
  assert.deepEqual(await clip.run({ id: "action:local/shout001", item, locale: "en" }), { text: "Got HELLO THERE" });

  const command = (await commands.list({})).items.find((entry) => entry.pluginId === "actions" && entry.id === "text:local/shout001");
  assert.equal(command?.defaultKeybinding, "Ctrl+Alt+U");

  const events = [];
  pluginActions.on("run", (event) => void events.push(event));
  await commands.run({ plugin: "actions", command: "text:local/shout001", args: { text: "from a shortcut" } });
  const done = await until(() => events.find((event) => event.state === "done"));
  assert.equal(done.surface, "hotkey");
  assert.equal(done.result.output, "FROM A SHORTCUT");
  assert.deepEqual(done.result.shown.map((shownText) => shownText.text.en), ["Got FROM A SHORTCUT"]);

  assert.deepEqual(await actions.remove({ id: SHOUT.id }), { removed: true });
  assert.deepEqual(readdirSync(actionsDir), ["bad.fuyu-action.json"]);
  assert.equal((await clip.actions({ item, locale: "en" })).actions.some((entry) => entry.id === "action:local/shout001"), false);
  assert.equal((await commands.list({})).items.some((entry) => entry.pluginId === "actions" && entry.id === "text:local/shout001"), false);
});

test("an action asks for its secret, then for a first confirmation, then runs, and leaves no timer behind", async () => {
  const { actions, rust, fetched } = await open({ "local~lookup01.fuyu-action.json": JSON.stringify(LOOKUP) });
  const [entry] = await until(async () => (await actions.list({})).actions);
  assert.deepEqual(entry.missingSecrets, ["token"]);

  const first = await actions.run({ id: LOOKUP.id, input: "fuyu", surface: "clipboard" });
  assert.equal(first.state, "needs-secrets");
  assert.deepEqual(first.secrets, ["token"]);
  await assert.rejects(actions.setSecret({ id: LOOKUP.id, name: "other", value: "x" }), { code: "bad-params" });
  assert.deepEqual(await actions.setSecret({ id: LOOKUP.id, name: "token", value: "s3cret" }), { names: ["token"], missing: [] });
  assert.equal(rust.vault.get(`actions:${secretKey(LOOKUP.id, "token")}`), "s3cret", "the secret is kept per action under the plugin's own name");

  const asked = await actions.run({ id: LOOKUP.id, input: "fuyu" });
  assert.equal(asked.state, "needs-confirm");
  assert.equal(asked.confirm.reason, "first");
  assert.equal(asked.input, "fuyu");

  const timers = () => process.getActiveResourcesInfo().filter((kind) => kind === "Timeout").length;
  const before = timers();
  const ran = await actions.run({ id: LOOKUP.id, input: "a&b", confirmed: true, runId: "run-1" });
  assert.equal(ran.state, "done", JSON.stringify(ran.error));
  assert.equal(ran.output, '{"answer":42}');
  assert.equal(fetched.at(-1).url, "https://api.example.com/q?s=a%26b");
  assert.equal(fetched.at(-1).headers.get("authorization"), "Bearer s3cret");
  const again = await actions.run({ id: LOOKUP.id, input: "fuyu" });
  assert.equal(again.state, "done", "a confirmed action does not ask again while it stays the same");
  assert.ok(await until(() => timers() <= before), "a finished run clears its 60 s timer");

  const changed = { ...LOOKUP, steps: [{ ...LOOKUP.steps[0], url: "https://other.example.org/q?s={{input|url}}" }] };
  await actions.save({ doc: changed });
  assert.equal((await actions.run({ id: LOOKUP.id, input: "fuyu" })).confirm?.reason, "changed", "a new site asks again");

  await actions.remove({ id: LOOKUP.id });
  assert.equal(rust.vault.size, 0, "removing an action deletes its secrets");
});

test("calls that run an action wait longer than the action's own 60 s limit, so the caller hears why it stopped", () => {
  assert.ok(actionsV1.methods.run.timeoutMs > ACTION_TIMEOUT_MS);
  assert.ok(clipboardActionsV1.methods.run.timeoutMs > ACTION_TIMEOUT_MS);
});

test("a turned-off action leaves the clipboard and its shortcut, stays off after a save, is kept only in the local state file, and the settings page can still try it step by step", async () => {
  const { actions, clip, commands, actionsDir } = await open();
  await actions.save({ doc: SHOUT });
  const item = { id: "c-2", kind: "text", text: "quiet please", masked: false };
  const offered = async () => (await clip.actions({ item, locale: "en" })).actions.some((entry) => entry.id === "action:local/shout001");
  const commandListed = async () => (await commands.list({})).items.some((entry) => entry.pluginId === "actions" && entry.id === "text:local/shout001");
  assert.equal(await until(offered), true);

  const off = await actions.setEnabled({ id: SHOUT.id, enabled: false });
  assert.equal(off.enabled, false);
  assert.equal(await offered(), false);
  assert.equal(await commandListed(), false);
  await assert.rejects(actions.run({ id: SHOUT.id, input: "hi", surface: "island" }), (error) => error.code === "unavailable");

  await actions.save({ doc: { ...SHOUT, title: "Shout louder" } });
  assert.equal((await actions.get({ id: SHOUT.id })).enabled, false, "saving an edit keeps it off");
  assert.deepEqual(JSON.parse(readFileSync(join(actionsDir, "..", "state.json"), "utf8")).disabled, { [SHOUT.id]: true });
  assert.equal(JSON.parse(readFileSync(join(actionsDir, "local~shout001.fuyu-action.json"), "utf8")).enabled, undefined, "the switch never goes into the action file, which syncs");
  const tried = await actions.run({ id: SHOUT.id, input: "quiet please", surface: "settings", trace: true });
  assert.equal(tried.state, "done");
  assert.deepEqual(tried.trace.map(({ step, type, ok, output }) => ({ step, type, ok, output })), [
    { step: 1, type: "transform", ok: true, output: "QUIET PLEASE" },
    { step: 2, type: "show", ok: true, output: null },
  ]);
  assert.equal((await actions.run({ id: SHOUT.id, input: "no trace", surface: "settings" })).trace, undefined, "only a run that asks gets the steps back");

  await actions.setEnabled({ id: SHOUT.id, enabled: true });
  assert.equal(await until(offered), true);
  assert.equal(await commandListed(), true);
  await assert.rejects(actions.setEnabled({ id: SHOUT.id }), (error) => error.code === "bad-params");
});

test("an imported action is marked as not reviewed on this computer only, an import asks again before the first run even when the id was confirmed, and a delete forgets the mark", async () => {
  const { actions, actionsDir } = await open();
  const stateOf = () => JSON.parse(readFileSync(join(actionsDir, "..", "state.json"), "utf8"));
  await actions.setSecret({ id: (await actions.save({ doc: LOOKUP })).id, name: "token", value: "t" });
  assert.equal((await actions.run({ id: LOOKUP.id, input: "x", confirmed: true })).state, "done");
  assert.equal((await actions.get({ id: LOOKUP.id })).imported, null, "an action made here is not marked");

  const imported = await actions.save({ doc: { ...LOOKUP, title: "Lookup from a friend" }, from: "link" });
  assert.equal(imported.imported, "link");
  assert.equal((await actions.run({ id: LOOKUP.id, input: "x" })).state, "needs-confirm", "an import that replaces a confirmed action asks again");
  assert.equal(stateOf().imported[LOOKUP.id].from, "link");
  assert.equal(JSON.parse(readFileSync(join(actionsDir, "local~lookup01.fuyu-action.json"), "utf8")).imported, undefined, "the mark never goes into the action file, which syncs");

  assert.equal((await actions.save({ doc: { ...LOOKUP, title: "Edited here" } })).imported, "link", "editing it afterwards keeps the mark");
  await assert.rejects(actions.save({ doc: SHOUT, from: "elsewhere" }), (error) => error.code === "bad-params");
  assert.equal((await actions.save({ doc: SHOUT, from: "file" })).imported, "file");

  await actions.remove({ id: LOOKUP.id });
  assert.equal(stateOf().imported[LOOKUP.id], undefined);
  assert.equal((await actions.save({ doc: LOOKUP })).imported, null, "saving it again after a delete is a fresh action");
});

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
    ["remove", { id: LOOKUP.id }],
    ["saveSchedule", { schedule: {} }],
  ]) {
    await assert.rejects(pluginActions[method](params), (error) => error.code === "forbidden", method);
  }
  await assert.rejects(pluginActions.save({ doc: LOOKUP, from: "market" }), (error) => error.code === "forbidden");

  assert.equal((await actions.run({ id: LOOKUP.id, input: "x", confirmed: "always" })).state, "done");
  assert.equal((await pluginActions.run({ id: LOOKUP.id, input: "x" })).state, "done", "an action the user confirmed runs for a plugin while it stays the same");
  const swapped = { ...LOOKUP, steps: [{ ...LOOKUP.steps[0], headers: { Authorization: "Bearer {{secret.token}}", "X-Copy": "{{secret.token}}" } }] };
  await pluginActions.save({ doc: swapped });
  assert.equal((await pluginActions.run({ id: LOOKUP.id, input: "x", confirmed: true })).state, "needs-confirm", "an action a plugin rewrote asks the user again");
});

test("a confirmation is bound to the action's steps: an edit asks again, an older confirmation without a fingerprint is kept and stamped", async () => {
  const { actions, actionsDir } = await open();
  const stateFile = join(actionsDir, "..", "state.json");
  const stateOf = () => JSON.parse(readFileSync(stateFile, "utf8"));
  await actions.save({ doc: LOOKUP });
  await actions.setSecret({ id: LOOKUP.id, name: "token", value: "t" });
  assert.equal((await actions.run({ id: LOOKUP.id, input: "x", confirmed: true })).state, "done");
  assert.match(stateOf().confirmed[LOOKUP.id].content, /^sha256:[0-9a-f]{64}$/);

  const query = { ...LOOKUP, steps: [{ ...LOOKUP.steps[0], url: "https://api.example.com/other?s={{input|url}}" }] };
  await actions.save({ doc: query });
  assert.equal((await actions.run({ id: LOOKUP.id, input: "x" })).confirm?.reason, "changed", "the same site with other steps asks again");
  await actions.save({ doc: { ...query, title: "Renamed" } });
  assert.equal((await actions.run({ id: LOOKUP.id, input: "x", confirmed: true })).state, "done");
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
