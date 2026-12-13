import assert from "node:assert/strict";
import { join } from "node:path";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { defineService } from "@fuyu/plugin-base/services";
import { eventually, launch, window as openWindow } from "./peer-harness.mjs";
import { builtinFiles, config, workspace } from "./workspace.mjs";

const cleanup = [];
after(async () => {
  for (const step of [...cleanup].reverse()) await step();
});

const pkgJson = (name, repo, app) =>
  JSON.stringify({
    name,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: `github:${repo}`,
    engines: { fuyu: ">=0.3.17-beta.6" },
    fuyu: {
      manifest: 1,
      displayName: { "zh-CN": name, en: name },
      description: { "zh-CN": "测试", en: "Test" },
      icon: "icon.png",
      categories: ["utilities"],
      host: "host.mjs",
      ...app,
    },
  });

const SINK_SCHEMA = {
  type: "object",
  required: ["title"],
  properties: {
    id: { type: "string" },
    title: { type: "string", minLength: 1 },
    command: { type: "string" },
    format: { type: "string", enum: ["markdown", "plain"] },
  },
  additionalProperties: true,
};

async function start(files, options = {}) {
  const made = workspace(files);
  cleanup.push(made.remove);
  const resolved = options.builtins ? { ...options, builtins: join(made.dir, options.builtins) } : options;
  const host = await startHost({ dir: made.dir, ...resolved });
  cleanup.push(() => host.stop());
  await host.settle();
  return { host, made };
}

test("two third-party plugins collaborate via declarative fuyu.contributes (waking dormant contributor) and runtime contribute with schema & auto-cleanup", async () => {
  const probeService = defineService("alice.probe/v1", {
    methods: { list: true, invoke: true, changes: true, addBad: true },
    events: {},
  });
  const aliceHost = `import { defineService } from "@fuyu/plugin-base/services";
const probe = defineService("alice.probe/v1", { methods: { list: true, invoke: true, changes: true, addBad: true }, events: {} });
export const inject = ["extensions"];
export function apply(ctx) {
  const history = [];
  const handle = ctx.extensions.define("alice.sinks/v1", {
    onChange: (entries) => history.push(entries.map((e) => ({ id: e.id, plugin: e.plugin, kind: e.kind }))),
  });
  ctx.services.provide(probe, {
    list: () => handle.list().map(({ id, plugin, kind, data, command }) => ({ id, plugin, kind, data, command })),
    invoke: ({ id, payload }) => handle.invoke(id, payload),
    changes: () => history,
    addBad: () => {
      try {
        ctx.extensions.contribute("alice.sinks/v1", { id: "bad", data: { title: "" } });
        return { code: null };
      } catch (error) {
        return { code: error.code };
      }
    },
  });
}
`;
  const bobHost = `export const inject = ["commands", "extensions"];
export function apply(ctx) {
  ctx.commands.register("save-note", (args) => ({ savedBy: "obsidian-cmd", title: args?.title ?? "" }));
  ctx.extensions.contribute("alice.sinks/v1", {
    id: "obsidian-live",
    order: -1,
    data: { title: "Obsidian Live", format: "markdown" },
    handler: (payload) => ({ savedBy: "obsidian-live", title: payload?.title ?? "" }),
  });
}
`;
  const { host, made } = await start({
    "alice/package.json": pkgJson("@alice/notes", "alice/notes", {
      inject: { required: ["extensions"] },
      provides: ["alice.probe/v1"],
      extensionPoints: { "alice.sinks/v1": { description: "Note sinks", schema: SINK_SCHEMA } },
    }),
    "alice/host.mjs": aliceHost,
    "bob/package.json": pkgJson("@bob/obsidian", "bob/obsidian", {
      inject: { required: ["commands", "extensions"] },
      commands: [{ id: "save-note", title: { "zh-CN": "保存", en: "Save" } }],
      activation: ["command:save-note"],
      contributes: {
        "alice.sinks/v1": [{ id: "obsidian", title: "Obsidian Vault", command: "save-note", format: "markdown" }],
      },
    }),
    "bob/host.mjs": bobHost,
    "plugins.yml": config([
      { id: '"@alice/notes"', name: "./alice/host.mjs", extra: "  source: dev\n  path: ./alice\n" },
      { id: '"@bob/obsidian"', name: "./bob/host.mjs", extra: "  source: dev\n  path: ./bob\n" },
    ]),
  });

  const bobBefore = host.status().find((item) => item.id === "@bob/obsidian");
  assert.equal(bobBefore.state, "dormant");

  const client = host.ctx.services.get(probeService);
  const initial = await client.list();
  assert.equal(initial.length, 1);
  assert.equal(initial[0].id, "obsidian");
  assert.equal(initial[0].plugin, "@bob/obsidian");
  assert.equal(initial[0].kind, "declarative");

  const bad = await client.addBad();
  assert.equal(bad.code, "bad-contribution");

  const invoked = await client.invoke({ id: "obsidian", payload: { title: "Daily Note" } });
  assert.deepEqual(invoked, { savedBy: "obsidian-cmd", title: "Daily Note" });

  const bobAfter = host.status().find((item) => item.id === "@bob/obsidian");
  assert.equal(bobAfter.state, "running");

  const both = await client.list();
  assert.deepEqual(both.map((item) => [item.id, item.kind]), [["obsidian-live", "runtime"], ["obsidian", "declarative"]]);
  assert.deepEqual(await client.invoke({ id: "obsidian-live", payload: { title: "Live Note" } }), { savedBy: "obsidian-live", title: "Live Note" });

  made.write({
    "plugins.yml": config([
      { id: '"@alice/notes"', name: "./alice/host.mjs", extra: "  source: dev\n  path: ./alice\n" },
      { id: '"@bob/obsidian"', name: "./bob/host.mjs", disabled: true, extra: "  source: dev\n  path: ./bob\n" },
    ]),
  });
  const include = [...host.ctx.loader.entries()].find((entry) => entry.subtree)?.subtree;
  await include.refresh();
  await host.settle();

  const afterDisable = await client.list();
  assert.deepEqual(afterDisable, []);
  const changes = await client.changes();
  assert.ok(changes.length >= 2);
  assert.deepEqual(changes.at(-1), []);
});

test("contribute-before-define keeps valid contributions and filters invalid ones once defined", async () => {
  const { host } = await start({
    "plugins.yml": config([]),
  });
  const offValid = host.ctx.extensions.contribute("alice.sinks/v1", {
    id: "early-good",
    data: { title: "Early Good" },
    handler: (payload) => `ok:${payload}`,
  });
  const offInvalid = host.ctx.extensions.contribute("alice.sinks/v1", {
    id: "early-bad",
    data: { title: "" },
    handler: () => "bad",
  });
  const handle = host.ctx.extensions.define("alice.sinks/v1", { schema: SINK_SCHEMA });
  assert.deepEqual(handle.list().map((item) => item.id), ["early-good"]);
  assert.equal(await handle.invoke("early-good", "ping"), "ok:ping");
  await offValid();
  await offInvalid();
  assert.deepEqual(handle.list(), []);
  await handle.dispose();
});

test("allowHandoff transfers ownership to a replaces plugin while preserving all contributions and restores on stop", async () => {
  const ctrl = defineService("ctrl.check/v1", { methods: { state: true, run: true }, events: {} });
  const builtinCode = `import { defineService } from "@fuyu/plugin-base/services";
const ctrl = defineService("ctrl.check/v1", { methods: { state: true, run: true }, events: {} });
export const inject = ["extensions"];
export function apply(ctx) {
  const events = [];
  const handle = ctx.extensions.define("translator.engines/v1", {
    allowHandoff: true,
    service: "translator/v1",
    onHandoff: (ev) => events.push(ev),
  });
  ctx.services.provide(ctrl, {
    state: () => ({ active: handle.active, ids: handle.list().map((e) => e.id), events }),
    run: ({ id, text }) => handle.invoke(id, text),
  });
}
`;
  const engineCode = `export const inject = ["extensions"];
export function apply(ctx) {
  ctx.extensions.contribute("translator.engines/v1", {
    id: "deepl",
    data: { label: "DeepL" },
    handler: (text) => "DL:" + text,
  });
}
`;
  const replacerService = defineService("carol.tr/v1", { methods: { state: true, run: true }, events: {} });
  const replacerCode = `import { defineService } from "@fuyu/plugin-base/services";
const svc = defineService("carol.tr/v1", { methods: { state: true, run: true }, events: {} });
export const inject = ["extensions"];
export function apply(ctx) {
  const handle = ctx.extensions.define("translator.engines/v1", { service: "translator/v1" });
  ctx.services.provide(svc, {
    state: () => ({ active: handle.active, ids: handle.list().map((e) => e.id) }),
    run: ({ id, text }) => handle.invoke(id, text),
  });
}
`;
  const bFiles = builtinFiles([{ id: "translator", kind: "builtin", file: "host.mjs" }], { "host.mjs": builtinCode });
  const { host, made } = await start(
    {
      ...bFiles,
      "engine/package.json": pkgJson("@bob/deepl", "bob/deepl", { inject: { required: ["extensions"] } }),
      "engine/host.mjs": engineCode,
      "carol/package.json": pkgJson("@carol/translator", "carol/translator", {
        inject: { required: ["extensions"] },
        provides: ["carol.tr/v1"],
        replaces: ["translator/v1"],
      }),
      "carol/host.mjs": replacerCode,
      "plugins.yml": config([
        { id: '"@bob/deepl"', name: "./engine/host.mjs", extra: "  source: dev\n  path: ./engine\n" },
        { id: '"@carol/translator"', name: "./carol/host.mjs", disabled: true, extra: "  source: dev\n  path: ./carol\n" },
      ]),
    },
    { builtins: join("builtins") },
  );

  const builtClient = host.ctx.services.get(ctrl);
  assert.deepEqual((await builtClient.state()).ids, ["deepl"]);
  assert.equal((await builtClient.state()).active, true);
  assert.equal(await builtClient.run({ id: "deepl", text: "hi" }), "DL:hi");

  made.write({
    "plugins.yml": config([
      { id: '"@bob/deepl"', name: "./engine/host.mjs", extra: "  source: dev\n  path: ./engine\n" },
      { id: '"@carol/translator"', name: "./carol/host.mjs", extra: "  source: dev\n  path: ./carol\n" },
    ]),
  });
  const include = [...host.ctx.loader.entries()].find((entry) => entry.subtree)?.subtree;
  await include.refresh();
  await host.settle();

  const carolClient = host.ctx.services.get(replacerService);
  assert.equal((await builtClient.state()).active, false);
  assert.equal((await carolClient.state()).active, true);
  assert.deepEqual((await carolClient.state()).ids, ["deepl"]);
  assert.equal(await carolClient.run({ id: "deepl", text: "world" }), "DL:world");

  made.write({
    "plugins.yml": config([
      { id: '"@bob/deepl"', name: "./engine/host.mjs", extra: "  source: dev\n  path: ./engine\n" },
      { id: '"@carol/translator"', name: "./carol/host.mjs", disabled: true, extra: "  source: dev\n  path: ./carol\n" },
    ]),
  });
  await include.refresh();
  await host.settle();

  const restored = await builtClient.state();
  assert.equal(restored.active, true);
  assert.deepEqual(restored.ids, ["deepl"]);
  assert.equal(restored.events.at(-1).active, true);
});

test("restricted host plugin contributes via fuyu.contributes and runtime ctx.extensions.contribute with cross-process reverse RPC callback", async () => {
  const aliceCode = `import { defineService } from "@fuyu/plugin-base/services";
const api = defineService("alice.notes/v1", { methods: { list: true, invoke: true }, events: {} });
export const inject = ["extensions"];
export function apply(ctx) {
  const handle = ctx.extensions.define("alice.sinks/v1", {});
  ctx.services.provide(api, {
    list: () => handle.list().map(({ id, plugin, kind, data }) => ({ id, plugin, kind, data })),
    invoke: ({ id, payload }) => handle.invoke(id, payload),
  });
}
`;
  const bobRestrictedCode = `export const inject = ["commands", "extensions"];
export function apply(ctx) {
  let defineCode = null;
  try {
    ctx.extensions.define("bob.blocked/v1", {});
  } catch (error) {
    defineCode = error.code;
  }
  ctx.commands.register("save-restricted", (args) => ({ from: "restricted-cmd", text: args?.text ?? "", defineCode }));
  ctx.extensions.contribute("alice.sinks/v1", {
    id: "bob-fn",
    data: { title: "Bob Handler" },
    handler: (payload) => ({ from: "restricted-handler", text: payload?.text ?? "", defineCode }),
  });
}
`;
  const made = workspace({
    "alice/package.json": pkgJson("@alice/notes", "alice/notes", {
      inject: { required: ["extensions"] },
      provides: ["alice.notes/v1"],
      extensionPoints: { "alice.sinks/v1": {} },
    }),
    "alice/host.mjs": aliceCode,
    "packages/@bob/restricted/package.json": pkgJson("@bob/restricted", "bob/restricted", {
      inject: { required: ["commands", "extensions"] },
      commands: [{ id: "save-restricted", title: { "zh-CN": "保存", en: "Save" } }],
      contributes: {
        "alice.sinks/v1": [{ id: "bob-decl", title: "Bob Decl", command: "save-restricted" }],
      },
    }),
    "packages/@bob/restricted/host.mjs": bobRestrictedCode,
    "plugins.yml": config([
      { id: '"@alice/notes"', name: "./alice/host.mjs", extra: "  source: dev\n  path: ./alice\n" },
      { id: '"@bob/restricted"', name: "./host.mjs", extra: "  source: manual\n" },
    ]),
  });
  cleanup.push(made.remove);

  const mainHost = launch(made.dir, ["--tier", "main"]);
  const ready = await mainHost.next((msg) => msg.method === "ready");
  const peer = await mainHost.call("peer.issue");
  const restrictedHost = launch(made.dir, ["--tier", "restricted", "--peer-port", String(peer.port), "--peer-token", peer.token]);
  await restrictedHost.next((msg) => msg.method === "ready");

  const callWin = await openWindow(ready.params.windows.port, ready.params.windows.token);
  await eventually(async () => {
    const items = await callWin("service.call", { service: "alice.notes/v1", method: "list", params: null });
    return Array.isArray(items) && items.some((item) => item.id === "bob-fn") && items.some((item) => item.id === "bob-decl");
  }, "restricted contributions visible in main host");

  const cmdRes = await callWin("service.call", { service: "alice.notes/v1", method: "invoke", params: { id: "bob-decl", payload: { text: "hello-cmd" } } });
  assert.deepEqual(cmdRes, { from: "restricted-cmd", text: "hello-cmd", defineCode: "restricted" });

  const fnRes = await callWin("service.call", { service: "alice.notes/v1", method: "invoke", params: { id: "bob-fn", payload: { text: "hello-fn" } } });
  assert.deepEqual(fnRes, { from: "restricted-handler", text: "hello-fn", defineCode: "restricted" });

  restrictedHost.child.kill("SIGKILL");
  await eventually(async () => {
    const items = await callWin("service.call", { service: "alice.notes/v1", method: "list", params: null });
    return Array.isArray(items) && !items.some((item) => item.id === "bob-fn");
  }, "remote runtime contribution cleaned up when restricted host exits");
});
