import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { actionsV1 } from "@fuyu/plugin-services";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";
import { PassThrough } from "node:stream";
import { canonicalActionText } from "../../../packages/plugin-market/src/index.mjs";
import { SETTINGS_ONLY_METHODS, createMarketService } from "../../../src/desktop/ui/features/updater/host/market.mjs";
import { DAY, binRes, createMarketWorld, iso, revocation } from "./market-v3-fixtures.mjs";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));
const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

async function actionsHost() {
  const dir = mkdtempSync(join(tmpdir(), "market-actions-host-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const rpc = connect({ input: toHost, write: (text) => fromHost.write(text) });
  fromHost.on("data", (chunk) => {
    for (const line of String(chunk).split("\n").filter(Boolean)) {
      const message = JSON.parse(line);
      if (message.id !== undefined) toHost.write(`${JSON.stringify({ jsonrpc: "2.0", id: message.id, result: message.method === "pluginKernel.secretList" ? { names: [] } : {} })}\n`);
    }
  });
  const host = await startHost({ dir, dataDir: join(dir, "data"), builtins: BUILTINS, rpc });
  cleanup.push(() => host.stop());
  await host.settle();
  let actions;
  await host.ctx.plugin({ name: "caller", apply: (ctx) => void (actions = ctx.services.get(actionsV1)) });
  assert.ok(actions);
  return { actions: new Proxy({}, { get: (_, method) => (params) => host.serviceHub.callFromWindow({ service: "actions/v1", method, params }, "settings") }), stateFile: join(dir, "data", "actions", "state.json") };
}

const action = (version, over = {}) => ({
  format: 1,
  id: "@someone/gh-search",
  version,
  title: { "zh-CN": "用 GitHub 搜", en: "Search GitHub" },
  description: { "zh-CN": "用 GitHub 搜选中的文字", en: "Search GitHub for the selection" },
  icon: "search",
  engines: { fuyu: ">=0.3.0" },
  accepts: { input: "text" },
  surfaces: ["selection", "clipboard"],
  steps: [{ type: "openUrl", url: "https://github.com/search?q={{input|url}}" }],
  ...over,
});

async function world(prefix) {
  const market = createMarketWorld(prefix);
  cleanup.push(market.cleanup);
  const { actions, stateFile } = await actionsHost();
  const service = createMarketService({ ...market.options, actions });
  const listed = [];
  const publish = (doc, { daysAgo = 10, text = canonicalActionText(doc), risk = "low", sha256 } = {}) => {
    const url = `https://raw.githubusercontent.com/TixXin/fuyu-plugins/${"a".repeat(40)}/actions/someone/${doc.id.split("/")[1]}-${doc.version}.fuyu-action.json`;
    const bytes = Buffer.from(text, "utf8");
    market.routes.set(url, () => binRes(bytes));
    listed.unshift({
      version: doc.version, url, sha256: sha256 ?? createHash("sha256").update(bytes).digest("hex"), size: bytes.length, engines: doc.engines, risk,
      title: doc.title, description: doc.description, icon: doc.icon, publishedAt: iso(market.clock.now - daysAgo * DAY), reviewedAt: iso(market.clock.now - daysAgo * DAY),
    });
    return listed[0];
  };
  let serial = 1;
  const putIndex = () => market.putIndex(serial++, [], { actions: [{ id: "@someone/gh-search", publisher: { github: "someone", official: false }, versions: [...listed] }] });
  return { market, service, actions, stateFile, publish, putIndex, listed };
}

const catalogOf = async (service) => (await service.catalog()).actions.find((item) => item.id === "@someone/gh-search");

test("the catalog lists market actions, and installing one saves the checked file through actions/v1 as a market action", async () => {
  const { market, service, actions, publish, putIndex } = await world("market-actions-install-");
  publish(action("1.0.0"));
  putIndex();
  await service.refresh();
  const before = await catalogOf(service);
  assert.equal(before.installed, null);
  assert.equal(before.candidate.version, "1.0.0");
  assert.equal(before.risk, "low");
  assert.deepEqual(before.title, action("1.0.0").title);

  const details = await service.actionDetails({ id: "@someone/gh-search" });
  assert.equal(details.version, "1.0.0");
  assert.deepEqual(details.summary.domains, ["github.com"]);
  assert.deepEqual(details.doc.steps, action("1.0.0").steps);
  assert.deepEqual(details.versions.map((item) => item.version), ["1.0.0"]);

  const installed = await service.installAction({ id: "@someone/gh-search" });
  assert.equal(installed.version, "1.0.0");
  const entry = await actions.get({ id: "@someone/gh-search" });
  assert.equal(entry.imported, null);
  assert.equal(entry.enabled, true);
  const after = await catalogOf(service);
  assert.equal(after.installed, "market");
  assert.equal(after.installedVersion, "1.0.0");
  assert.equal(after.candidate, null);
  assert.equal(service.hasActions(), true);

  await service.uninstallAction({ id: "@someone/gh-search" });
  assert.equal((await catalogOf(service)).installed, null);
  await assert.rejects(service.installAction({ id: "@someone/nothing" }), (error) => error.code === "not-found");
  assert.ok(market.routes.size > 0);
});

test("an imported copy with the same id shows as another action, and installing from the market replaces it and drops the not-reviewed mark", async () => {
  const { service, actions, publish, putIndex } = await world("market-actions-imported-");
  publish(action("1.0.0"));
  putIndex();
  await service.refresh();
  await actions.save({ doc: action("1.0.0", { title: { "zh-CN": "改过的", en: "Changed" } }), from: "file" });
  const other = await catalogOf(service);
  assert.equal(other.installed, "other");
  assert.equal(other.installedVersion, "1.0.0");
  await service.installAction({ id: "@someone/gh-search" });
  const entry = await actions.get({ id: "@someone/gh-search" });
  assert.equal(entry.imported, null);
  assert.deepEqual(entry.doc.title, action("1.0.0").title);
  assert.equal((await catalogOf(service)).installed, "market");
});

test("a file that does not match the index is refused: wrong hash, wrong risk, wrong id", async () => {
  const { service, publish, putIndex, listed } = await world("market-actions-bad-");
  publish(action("1.0.0"), { sha256: "0".repeat(64) });
  putIndex();
  await service.refresh();
  await assert.rejects(service.installAction({ id: "@someone/gh-search" }), (error) => error.code === "bad-hash");
  listed.length = 0;
  publish(action("1.0.0"), { risk: "medium" });
  putIndex();
  await service.refresh();
  await assert.rejects(service.installAction({ id: "@someone/gh-search" }), (error) => error.code === "invalid" && /risk/.test(error.message));
  listed.length = 0;
  publish(action("1.0.0", { id: "@someone/other" }));
  putIndex();
  await service.refresh();
  await assert.rejects(service.installAction({ id: "@someone/gh-search" }), (error) => error.code === "invalid" && /@someone\/other/.test(error.message));
});

test("installed market actions update by themselves once the new version has cooled down for 3 days", async () => {
  const { market, service, actions, publish, putIndex } = await world("market-actions-update-");
  publish(action("1.0.0"));
  putIndex();
  await service.refresh();
  await service.installAction({ id: "@someone/gh-search" });

  publish(action("1.1.0", { keywords: ["gh"] }), { daysAgo: 1 });
  putIndex();
  const fresh = await service.refresh();
  assert.equal((await actions.get({ id: "@someone/gh-search" })).doc.version, "1.0.0", "a version younger than 3 days waits");
  const offered = fresh.actions.find((item) => item.id === "@someone/gh-search").candidate;
  assert.equal(offered.version, "1.1.0");
  assert.equal(offered.fresh, true);

  market.clock.now += 3 * DAY;
  putIndex();
  const updated = await service.refresh();
  assert.equal((await actions.get({ id: "@someone/gh-search" })).doc.version, "1.1.0");
  assert.deepEqual(updated.autoUpdated.plugins.map(({ name, from, to }) => ({ name, from, to })), [{ name: "@someone/gh-search", from: "1.0.0", to: "1.1.0" }]);
  assert.equal(updated.actions.find((item) => item.id === "@someone/gh-search").installedVersion, "1.1.0");
});

test("a revoked version is turned off, cannot be turned on or run, and comes back when the market lifts it", async () => {
  const { market, service, actions, stateFile, publish, putIndex } = await world("market-actions-revoked-");
  publish(action("1.0.0"));
  putIndex();
  await service.refresh();
  await service.installAction({ id: "@someone/gh-search" });

  market.putRevoked(1, [], { actions: [revocation("act-1", "@someone/gh-search", "1.0.0", "disable", "钓鱼")] });
  await service.refresh();
  const entry = await actions.get({ id: "@someone/gh-search" });
  assert.equal(entry.enabled, false);
  assert.deepEqual(entry.revoked, { version: "1.0.0", reason: { "zh-CN": "钓鱼", en: "钓鱼 (en)" } });
  assert.equal(JSON.parse(readFileSync(stateFile, "utf8")).revoked["@someone/gh-search"].version, "1.0.0");
  await assert.rejects(actions.setEnabled({ id: "@someone/gh-search", enabled: true }), (error) => error.code === "revoked");
  await assert.rejects(actions.run({ id: "@someone/gh-search", input: "x", surface: "settings" }), (error) => error.code === "revoked");
  const listed = await catalogOf(service);
  assert.equal(listed.revoked.level, "disable");
  assert.equal(listed.candidate, null);

  market.putRevoked(2, [], { actions: [revocation("act-1", "@someone/gh-search", "1.0.0", "disable", "钓鱼")], withdrawn: [{ id: "act-1", reason: { "zh-CN": "误报", en: "Mistake" } }] });
  await service.refresh();
  const lifted = await actions.get({ id: "@someone/gh-search" });
  assert.equal(lifted.revoked, null);
  assert.equal(lifted.enabled, true);
});

test("installing and removing actions only answers the settings window", () => {
  assert.ok(SETTINGS_ONLY_METHODS.includes("installAction"));
  assert.ok(SETTINGS_ONLY_METHODS.includes("uninstallAction"));
  assert.ok(!SETTINGS_ONLY_METHODS.includes("actionDetails"));
});

test("with the actions plugin off the catalog still lists market actions and says it cannot tell what is installed", async () => {
  const market = createMarketWorld("market-actions-off-");
  cleanup.push(market.cleanup);
  const service = createMarketService({ ...market.options, actions: { list: async () => Promise.reject(Object.assign(new Error("off"), { code: "not-ready" })) } });
  const doc = action("1.0.0");
  const bytes = Buffer.from(canonicalActionText(doc));
  market.putIndex(1, [], {
    actions: [{ id: doc.id, publisher: { github: "someone", official: false }, versions: [{ version: "1.0.0", url: "https://raw.githubusercontent.com/x/y/z/a.fuyu-action.json", sha256: createHash("sha256").update(bytes).digest("hex"), size: bytes.length, engines: doc.engines, risk: "low", title: doc.title, description: doc.description, publishedAt: iso(market.clock.now - 10 * DAY), reviewedAt: iso(market.clock.now - 10 * DAY) }] }],
  });
  const snapshot = await service.refresh();
  assert.equal(snapshot.actionsAvailable, false);
  assert.equal(snapshot.actions[0].installed, null);
});
