import assert from "node:assert/strict";
import { join } from "node:path";
import { after, test } from "node:test";
import { startHost } from "../src/host/kernel.mjs";
import { FILES, launch } from "./peer-harness.mjs";
import { until, workspace } from "./workspace.mjs";

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

const WIDGET_SLOT = "island.widget/v1";

const files = (root, name, app = {}) => ({
  [`${root}/package.json`]: JSON.stringify({
    name,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: `github:${name.slice(1).split("/")[0]}/plugins`,
    engines: { fuyu: ">=0.5.0" },
    fuyu: {
      manifest: 1,
      displayName: { "zh-CN": name, en: name },
      description: { "zh-CN": "测试", en: "Test" },
      icon: "icon.png",
      categories: ["utilities"],
      host: "host.mjs",
      client: { island: "island.js", settings: "settings.js" },
      slots: [WIDGET_SLOT],
      ...app,
    },
  }),
  [`${root}/host.mjs`]: "export function apply() {}\n",
  [`${root}/island.js`]: "export default () => {};\n",
  [`${root}/island.css`]: ".x { color: red; }\n",
  [`${root}/settings.js`]: "export default () => {};\n",
});

const PLUGINS = [
  { id: "@ann/hand", yml: "  source: manual\n" },
  { id: "@ann/hand-lazy", yml: "  source: manual\n", app: { activation: ["window:island"] } },
  { id: "@acme/team", yml: "  source: market\n  unreviewed: true\n" },
  { id: "@ann/hand-trusted", yml: "  source: manual\n  trusted: true\n" },
  { id: "@acme/team-trusted", yml: "  source: market\n  unreviewed: true\n  trusted: true\n" },
  { id: "@fuyu/signed", yml: "  source: manual\n  verified: true\n  official: true\n" },
  { id: "@fuyu/weather", yml: "  source: market\n  official: true\n" },
  { id: "@ann/market", yml: "  source: market\n" },
];

const ymlOf = (list) => list.map(({ id, yml }) => `- id: "${id}"\n${yml}`).join("");
const DEV_YML = '- id: "@ann/dev"\n  source: dev\n  path: ../dev-src\n';

async function open(list = PLUGINS) {
  const space = workspace({
    "builtins/builtins.json": JSON.stringify({ format: 1, plugins: [{ id: "clock", kind: "builtin", root: "clock", host: "host.mjs" }] }),
    "builtins/clock/host.mjs": `export const inject = ["clients"];\nexport function apply(ctx) {\n  ctx.clients.add("island", new URL("./island.js", import.meta.url).href);\n}\n`,
    "builtins/clock/island.js": "export default () => {};\n",
    ...files("dev-src", "@ann/dev"),
    "data/plugins.yml": ymlOf(list) + DEV_YML,
    ...Object.assign({}, ...list.map(({ id, app }) => files(`data/packages/${id}`, id, app))),
  });
  cleanup.push(space.remove);
  const host = await startHost({ dir: join(space.dir, "data"), builtins: join(space.dir, "builtins"), tier: "main", enableWorkerPool: false, memorySampling: false, watch: true });
  cleanup.push(() => host.stop());
  await host.settle();
  for (const id of host.restrictedIds()) {
    host.peer.statuses.set(id, { id, state: id.endsWith("-lazy") ? "dormant" : "running", tier: "restricted" });
  }
  host.peer.changed();
  return { host, space };
}

const windowsOf = (host, id) => host.clients().filter((entry) => entry.plugin === id).map((entry) => entry.window).sort();

test("windows get no interface files, placeholders or slot claims from plugins that run restricted", async () => {
  const { host } = await open();
  assert.deepEqual(host.restrictedIds().sort(), ["@acme/team", "@ann/hand", "@ann/hand-lazy"]);
  for (const id of host.restrictedIds()) assert.deepEqual(windowsOf(host, id), [], id);
  assert.deepEqual(host.dormantSlots().filter((entry) => host.restrictedIds().includes(entry.plugin)), []);
  assert.equal(host.peer.running("@ann/hand"), true, "the host part keeps running");
});

test("built-in, trusted, signed, market and development plugins keep handing out their interface files", async () => {
  const { host } = await open();
  for (const id of ["@ann/hand-trusted", "@acme/team-trusted", "@fuyu/signed", "@fuyu/weather", "@ann/market", "@ann/dev"]) {
    assert.deepEqual(windowsOf(host, id), ["island", "settings"], id);
  }
  assert.deepEqual(windowsOf(host, "clock"), ["island"]);
  const dev = host.clients("island").find((entry) => entry.plugin === "@ann/dev");
  assert.equal(dev.path, "dev/@ann/dev/island.js");
  assert.ok(dev.stylePath);
});

test("the status says which windows a restricted plugin is held back from, and only for those plugins", async () => {
  const { host } = await open();
  const held = Object.fromEntries(host.status().filter((plugin) => plugin.heldClients).map((plugin) => [plugin.id, plugin.heldClients]));
  assert.deepEqual(held, {
    "@ann/hand": ["island", "settings"],
    "@ann/hand-lazy": ["island", "settings"],
    "@acme/team": ["island", "settings"],
  });
});

test("trusting a plugin hands out its interface files and taking trust back withdraws them", async () => {
  const hand = PLUGINS[0];
  const { host, space } = await open([hand]);
  assert.deepEqual(windowsOf(host, hand.id), []);
  space.write({ "data/plugins.yml": ymlOf([{ ...hand, yml: `${hand.yml}  trusted: true\n` }]) + DEV_YML });
  assert.ok(await until(() => windowsOf(host, hand.id).length === 2));
  space.write({ "data/plugins.yml": ymlOf([hand]) + DEV_YML });
  assert.ok(await until(() => host.restrictedIds().includes(hand.id) && windowsOf(host, hand.id).length === 0));
  host.peer.statuses.set(hand.id, { id: hand.id, state: "running", tier: "restricted" });
  host.peer.changed();
  assert.deepEqual(windowsOf(host, hand.id), []);
});

test("Rust hears which package folders are held back, also when only that list changes", async () => {
  const space = workspace(FILES);
  cleanup.push(space.remove);
  const child = launch(space.dir, ["--tier", "main"]);
  const lists = [];
  child.onNotify((method, params) => method === "clients" && lists.push(params));
  const ready = await child.next((message) => message.method === "ready" || message.method === "fatal", 20_000);
  assert.equal(ready.method, "ready", JSON.stringify(ready));
  assert.deepEqual(lists.at(-1).held, ["packages/@ann/hand"]);

  const [hand, , , trusted] = PLUGINS;
  const { host, space: own } = await open([hand, trusted]);
  assert.deepEqual(host.ctx.clients.heldFolders(), ["packages/@ann/hand"]);
  const seen = [];
  host.watchClients(() => seen.push(host.ctx.clients.heldFolders()));
  own.write({ ...files("data/packages/@ann/late", "@ann/late"), "data/plugins.yml": ymlOf([hand, trusted, { id: "@ann/late", yml: "  source: manual\n" }]) + DEV_YML });
  assert.ok(await until(() => seen.at(-1)?.length === 2));
  assert.deepEqual(seen.at(-1), ["packages/@ann/hand", "packages/@ann/late"]);
});
