import assert from "node:assert/strict";
import { test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { cleanup, eventually, launch, manifest, window as openWindow } from "./peer-harness.mjs";
import { config, workspace } from "./workspace.mjs";

const NOTES = "@ann/notes";
const MARKET = "@ann/market";
const OTHER = "@ann/other";
const HAND = "@ann/hand";
const FAR = "@far/away";
const CASE = { timeout: 60_000 };

const NOTES_HOST = `
export const inject = ["commands"];
export function apply(ctx) {
  ctx.commands.view("find", () => ({ type: "detail", markdown: "notes" }));
  ctx.commands.onAction("find", () => ({ push: { view: { type: "detail", markdown: "next" } } }));
}
`;

const DRIVER_HOST = `
import { commandsV1 } from "@fuyu/plugin-base/services";
export const inject = ["commands"];
export function apply(ctx) {
  ctx.commands.register("drive", ({ method, params }) => ctx.services.get(commandsV1)[method](params));
}
`;

const title = { "zh-CN": "测试", en: "Test" };
const FIND = { plugin: NOTES, command: "find" };
const DETAIL = { type: "detail", markdown: "x" };

function space(extra = {}) {
  const pkg = (id, host, app) => ({ [`packages/${id}/package.json`]: manifest(id, app), [`packages/${id}/icon.png`]: "", [`packages/${id}/host.mjs`]: host });
  const drive = { commands: [{ id: "drive", title }] };
  const made = workspace({
    ...pkg(NOTES, NOTES_HOST, { commands: [{ id: "find", title, mode: "view" }] }),
    ...pkg(MARKET, DRIVER_HOST, { ...drive, ...extra }),
    ...pkg(OTHER, DRIVER_HOST, drive),
    ...pkg(HAND, "export function apply() {}\n", { commands: [{ id: "own", title, mode: "view" }] }),
    "plugins.yml": config([
      { id: `"${NOTES}"`, name: "./notes.mjs", extra: "  source: market\n" },
      { id: `"${MARKET}"`, name: "./market.mjs", extra: "  source: market\n" },
      { id: `"${OTHER}"`, name: "./other.mjs", extra: "  source: market\n" },
      { id: `"${HAND}"`, name: "./hand.mjs", extra: "  source: manual\n" },
    ]),
  });
  cleanup.push(made.remove);
  return made.dir;
}

async function openHost(options = {}) {
  const host = await startHost({ dir: space(), tier: "main", enableWorkerPool: false, ...options });
  cleanup.push(() => host.stop());
  await host.settle();
  host.peer.attach({ peerConnected: () => false, publish() {} }, host.restrictedIds, { serviceHub: host.serviceHub });
  const as = (plugin) => (method, params) => host.serviceHub.callFromWindow({ service: "commands/v1", method, params }, plugin ? "worker" : "main", plugin);
  return { host, as, views: host.commands.views };
}

function farAway(host, answer) {
  const forwarded = [];
  host.commands.remoteView = (kind, plugin, params) => {
    forwarded.push([kind, plugin, params.viewId ?? null]);
    return Promise.resolve(kind === "command.closeView" ? { closed: true } : answer(kind));
  };
  return forwarded;
}

test("a view id from another host that is already in use is refused and leaves the first view alone", CASE, async () => {
  const { host, as, views } = await openHost();
  const app = as();
  const market = as(MARKET);
  const { viewId } = await app("view", FIND);
  const { signal } = views.open.get(viewId).controller;
  let id = viewId;
  const forwarded = farAway(host, (kind) => (kind === "command.view" ? { viewId: id, view: DETAIL } : { push: { view: DETAIL, viewId: id } }));
  const far = { plugin: FAR, command: "find" };

  await assert.rejects(market("view", far), { code: "failed", message: /already in use/ });
  assert.deepEqual(await market("closeView", { viewId }), { closed: false });
  assert.equal(signal.aborted, false);
  assert.equal((await app("view", { ...FIND, viewId })).view.markdown, "notes");

  id = "view-far-1";
  await app("view", far);
  await assert.rejects(market("view", { plugin: "@far/other", command: "find" }), { code: "failed", message: /already in use/ });
  await assert.rejects(market("action", { ...far, viewId: id, action: "go" }), { code: "failed", message: /already in use/ });
  assert.deepEqual(await market("closeView", { viewId: id }), { closed: false });
  forwarded.length = 0;
  assert.deepEqual(await app("closeView", { viewId: id }), { closed: true });
  assert.deepEqual(forwarded, [["command.closeView", FAR, id]]);
});

test("two hosts never hand out the same view id", CASE, async () => {
  const [first, second] = [await openHost(), await openHost()];
  const now = Date.now;
  Date.now = () => 1_700_000_000_000;
  try {
    assert.notEqual(first.views.newId(), second.views.newId());
  } finally {
    Date.now = now;
  }
});

test("a view that Fuyu's own window opens has no plugin opener left from before, and forgetting a view aborts it", CASE, async () => {
  const { as, views } = await openHost();
  views.opened("view-again", { plugin: MARKET, window: "worker" });
  views.opened("view-again", { window: "main" });
  assert.equal(views.mayClose("view-again", NOTES, { plugin: MARKET, window: "worker" }), false);

  const { viewId } = await as()("view", FIND);
  const { signal } = views.open.get(viewId).controller;
  views.forget(viewId);
  assert.equal(signal.aborted, true);
});

test("a host that goes away takes its views and what its plugins opened with it", CASE, async () => {
  const { host, as, views } = await openHost();
  let next = 0;
  const forwarded = farAway(host, () => ({ viewId: `view-far-${++next}`, view: DETAIL }));
  const app = as();
  const far = (await as(MARKET)("view", { plugin: FAR, command: "find" })).viewId;
  const own = (await app("view", { plugin: HAND, command: "own" })).viewId;
  const opened = (await as(MARKET)("view", FIND)).viewId;
  forwarded.length = 0;

  host.isolated.gone(FAR);
  assert.equal(views.hasOpen(FAR), false);
  assert.equal(views.hasOpen(HAND), true);
  await assert.rejects(app("action", { plugin: FAR, command: "find", viewId: far, action: "go" }), { code: "not-found" });
  assert.deepEqual(await app("closeView", { viewId: far }), { closed: false });

  host.peer.gone();
  assert.equal(views.hasOpen(HAND), false);
  assert.deepEqual(await app("closeView", { viewId: own }), { closed: false });
  assert.deepEqual(forwarded, []);

  host.ctx.emit("plugin-base/remote-plugin-gone", MARKET);
  assert.deepEqual([...views.openers.keys()], []);
  assert.deepEqual(await app("closeView", { viewId: opened }), { closed: true }, "the view itself stays with its own plugin");
});

test("another host cannot answer a hand-installed plugin's action with a push into another plugin's view", CASE, async () => {
  const { host, as, views } = await openHost();
  const app = as();
  let push = {};
  farAway(host, (kind) => (kind === "command.view" ? { viewId: "view-hand", view: DETAIL } : { push }));
  const hand = { plugin: HAND, command: "own", viewId: "view-hand" };
  await app("view", { plugin: HAND, command: "own" });
  const act = () => app("action", { ...hand, action: "go" });

  for (const answer of [{ plugin: NOTES, command: "find" }, { plugin: NOTES, command: "find", view: DETAIL, viewId: "view-pushed" }]) {
    push = answer;
    await assert.rejects(act(), { code: "forbidden" });
    assert.equal(views.taken("view-pushed"), false);
  }
  for (const answer of [{ plugin: HAND, command: "own" }, { command: "own" }]) {
    push = answer;
    assert.deepEqual(await act(), { push });
  }
});

for (const [kind, scope] of [["a shared restricted host", null], ["a restricted host of its own", HAND]]) {
  const starting = async () => {
    const { host, as, views } = await openHost();
    let answer = null;
    farAway(host, () => new Promise((resolve) => (answer = resolve)));
    const report = (state, starts) => host.peer.call("peer.state", { plugins: [{ id: HAND, state, ...(starts ? { usage: { starts } } : {}) }] }, host.serviceHub, { scope });
    const ask = async (viewId) => {
      answer = null;
      const opening = as()("view", { plugin: HAND, command: "own" });
      await eventually(() => answer !== null, "the view request to leave");
      return async () => {
        answer({ viewId, view: DETAIL });
        await opening;
      };
    };
    return { views, report, ask };
  };

  test(`a restart in ${kind} drops the views of the instance that was running`, CASE, async () => {
    const { views, report, ask } = await starting();
    await report("running");
    await (await ask("view-old"))();
    views.opened("view-old-opened", { plugin: HAND, window: "worker" });
    await report("loading");
    assert.equal(views.taken("view-old"), false, "running -> loading ends the old instance");
    assert.deepEqual([...views.openers.keys()], []);
    await report("running");
    assert.equal(views.hasOpen(HAND), false);
  });

  test(`a restart in ${kind} too quick to be reported as stopped still drops the old views`, CASE, async () => {
    const { views, report, ask } = await starting();
    await report("running", 1);
    await (await ask("view-old"))();
    await report("running", 1);
    assert.equal(views.taken("view-old"), true, "the same instance keeps its view");
    await report("running", 2);
    assert.equal(views.hasOpen(HAND), false, "a second start ends the first instance");

    await report("waiting", 2);
    const finish = await ask("view-new");
    await report("running", 3);
    await finish();
    assert.equal(views.taken("view-new"), true, "a view asked for while waiting belongs to the instance that starts");
  });

  test(`a view asked for while its plugin waits to start in ${kind} is kept`, CASE, async () => {
    const { views, report, ask } = await starting();
    await report("dormant");
    const finish = await ask("view-new");
    for (const state of ["loading", "waiting", "running"]) await report(state);
    await finish();
    assert.equal(views.taken("view-new"), true, "dormant -> loading -> waiting -> running is one instance starting");
    await report("waiting");
    assert.equal(views.hasOpen(HAND), false, "running -> waiting ends it");
  });

  test(`a plugin that stops running in ${kind} takes its views and openers with it`, CASE, async () => {
    const { host, as, views } = await openHost();
    let next = 0;
    farAway(host, () => ({ viewId: `view-hand-${++next}`, view: DETAIL }));
    const report = (state) => host.peer.call("peer.state", { plugins: state ? [{ id: HAND, state }] : [] }, host.serviceHub, { scope });
    const open = async () => (await as()("view", { plugin: HAND, command: "own" })).viewId;
    const kept = (await as()("view", FIND)).viewId;

    for (const enteredRunning of [true, false]) {
      for (const state of ["failed", "disabled", null]) {
        await report("loading");
        const viewId = await open();
        views.opened("view-opened", { plugin: HAND, window: "worker" });
        if (enteredRunning) {
          await report("running");
          await report("running");
        }
        assert.equal(views.hasOpen(HAND), true, `${enteredRunning} before ${state}`);
        await report(state);
        assert.equal(views.hasOpen(HAND), false, `${enteredRunning} -> ${state}`);
        assert.equal(views.taken(viewId), false);
        assert.deepEqual([...views.openers.keys()], []);
      }
    }
    assert.equal(views.open.has(kept), true);
  });
}

test("an in-flight view or pushed action answer that arrives after its plugin stopped does not register a view", CASE, async () => {
  const { host, as, views } = await openHost();
  let pendingReply = null;
  farAway(host, () => new Promise((resolve) => (pendingReply = resolve)));
  const report = (state) => host.peer.call("peer.state", { plugins: state ? [{ id: HAND, state }] : [] }, host.serviceHub, { scope: HAND });

  await report("loading");
  const opening = as(MARKET)("view", { plugin: HAND, command: "own" });
  await eventually(() => pendingReply !== null, "the view request to leave");
  const finishOpen = pendingReply;
  pendingReply = null;
  await report("failed");
  finishOpen({ viewId: "view-late-open", view: DETAIL });
  await opening;
  assert.equal(views.hasOpen(HAND), false);
  assert.equal(views.taken("view-late-open"), false);
  assert.deepEqual([...views.openers.keys()], []);

  await report("running");
  const firstOpen = as()("view", { plugin: HAND, command: "own" });
  await eventually(() => pendingReply !== null, "the initial view request");
  const finishFirst = pendingReply;
  pendingReply = null;
  finishFirst({ viewId: "view-hand-live", view: DETAIL });
  await firstOpen;
  assert.equal(views.hasOpen(HAND), true);

  const acting = as(MARKET)("action", { plugin: HAND, command: "own", viewId: "view-hand-live", action: "go" });
  await eventually(() => pendingReply !== null, "the action request to leave");
  const finishAction = pendingReply;
  pendingReply = null;
  await report("failed");
  assert.equal(views.hasOpen(HAND), false);
  finishAction({ push: { view: DETAIL, viewId: "view-late-push" } });
  await acting;
  assert.equal(views.hasOpen(HAND), false);
  assert.equal(views.taken("view-late-push"), false);
  assert.deepEqual([...views.openers.keys()], []);

  let releaseLocal = null;
  await host.ctx.plugin({
    name: "slow-local",
    inject: ["commands"],
    apply(ctx) {
      ctx.commands.view("slow", () => DETAIL);
      ctx.commands.onAction("slow", () => new Promise((resolve) => (releaseLocal = resolve)));
    },
  });
  const localOpen = await as()("view", { plugin: "slow-local", command: "slow" });
  const localAct = as(MARKET)("action", { plugin: "slow-local", command: "slow", viewId: localOpen.viewId, action: "go" });
  await eventually(() => releaseLocal !== null, "the local action to start");
  views.forget(localOpen.viewId);
  releaseLocal({ push: { view: DETAIL } });
  const localResult = await localAct;
  assert.equal(views.hasOpen("slow-local"), false);
  assert.equal(localResult.push?.viewId, undefined);
  assert.deepEqual([...views.openers.keys()], []);
});

test("an action answered after its view was refreshed still opens the next level", CASE, async () => {
  const { host, as, views } = await openHost();
  const answers = [];
  await host.ctx.plugin({
    name: "slow-search",
    inject: ["commands"],
    apply(ctx) {
      ctx.commands.view("slow", () => DETAIL);
      ctx.commands.onAction("slow", () => new Promise((resolve) => answers.push(resolve)));
    },
  });
  const slow = { plugin: "slow-search", command: "slow" };
  const { viewId } = await as()("view", slow);
  const acting = as()("action", { ...slow, viewId, action: "go" });
  await eventually(() => answers.length === 1, "the action to start");
  assert.equal((await as()("view", { ...slow, viewId, query: "a" })).viewId, viewId);
  answers[0]({ push: { view: DETAIL } });
  const pushed = (await acting).push.viewId;
  assert.equal(typeof pushed, "string");
  assert.equal(views.taken(pushed), true);

  const again = as()("action", { ...slow, viewId: pushed, action: "go" });
  await eventually(() => answers.length === 2, "the action of the next level to start");
  answers[1]({});
  assert.deepEqual(await again, {});
});

test("a view that an action pushed belongs to the plugin that called the action", CASE, async () => {
  const { host, as } = await openHost();
  const app = as();
  const market = as(MARKET);
  let next = 0;
  const cases = [
    [FIND, () => {}],
    [{ plugin: FAR, command: "find" }, () => farAway(host, (kind) => (next += 1, kind === "command.view" ? { viewId: `view-far-${next}`, view: DETAIL } : { push: { view: DETAIL, viewId: `view-far-${next}` } }))],
  ];
  for (const [target, prepare] of cases) {
    prepare();
    const { viewId } = await app("view", target);
    const push = async (call) => (await call("action", { ...target, viewId, action: "go" })).push.viewId;
    const byApp = await push(app);
    const byMarket = await push(market);
    assert.deepEqual(await market("closeView", { viewId: byApp }), { closed: false }, target.plugin);
    assert.deepEqual(await as(OTHER)("closeView", { viewId: byMarket }), { closed: false }, target.plugin);
    assert.deepEqual(await market("closeView", { viewId: byMarket }), { closed: true }, target.plugin);
    assert.deepEqual(await app("closeView", { viewId: byApp }), { closed: true }, target.plugin);
  }
});

async function checkRealCaller(commands) {
  const drive = (plugin, method, params) => commands("run", { plugin, command: "drive", args: { method, params } });
  const byApp = (await commands("view", FIND)).viewId;
  const byMarket = (await drive(MARKET, "view", FIND)).viewId;
  const pushed = (await drive(MARKET, "action", { ...FIND, viewId: byApp, action: "go" })).push.viewId;
  for (const viewId of [byMarket, pushed]) assert.deepEqual(await drive(OTHER, "closeView", { viewId }), { closed: false });
  assert.deepEqual(await drive(MARKET, "closeView", { viewId: byApp }), { closed: false });
  for (const viewId of [byMarket, pushed]) assert.deepEqual(await drive(MARKET, "closeView", { viewId }), { closed: true });
  assert.deepEqual(await commands("closeView", { viewId: byApp }), { closed: true });
}

for (const [enableWorkerPool, where] of [[false, "the main host"], [true, "real workers"]]) {
  test(`plugins in ${where} close only the views they opened`, CASE, async () => {
    const { host, as } = await openHost({ enableWorkerPool });
    const running = (id) => host.status().find((plugin) => plugin.id === id)?.state === "running";
    await eventually(() => [NOTES, MARKET, OTHER].every(running), "the plugins to run");
    await checkRealCaller(as());
  });
}

test("a plugin in a process of its own closes only the views it opened", CASE, async () => {
  const dir = space({ isolation: "process" });
  const main = launch(dir, ["--tier", "main"]);
  const ready = await main.next((message) => message.method === "ready");
  const call = await openWindow(ready.params.windows.port, ready.params.windows.token);
  const { token } = await main.call("isolated.issue", { plugin: MARKET });
  const sub = launch(dir, ["--tier", "process", "--plugin", MARKET, "--peer-rpc", "--peer-token", token]);
  sub.onRequest((method, params) => {
    if (method === "isolated.call") return main.call("isolated.rpc", { token, method: params?.method, params: params?.params });
    throw new Error(`unexpected ${method}`);
  });
  main.onNotify((method, params) => {
    if (method === "isolated.push" && params?.plugin === MARKET) sub.notify(params.name, params.data, "isolated.push");
  });
  await sub.next((message) => message.method === "ready");
  await eventually(async () => {
    const status = await call("status");
    return [NOTES, MARKET, OTHER].every((id) => status.find((plugin) => plugin.id === id)?.state === "running");
  }, "the plugins to run");
  await checkRealCaller((method, params) => call("service.call", { service: "commands/v1", method, params }));
});
