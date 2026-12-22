import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { cleanup, eventually, launch, manifest, window } from "./peer-harness.mjs";
import { config, workspace } from "./workspace.mjs";

const NOTES = "@ann/notes";
const HAND = "@ann/hand";
const OWN_ONLY = { code: "forbidden", message: /a plugin installed by hand can only run its own commands/ };

const NOTES_HOST = `
import { writeFileSync } from "node:fs";
export const inject = ["commands"];
export function apply(ctx) {
  ctx.commands.register("save", (args) => {
    writeFileSync(new URL("./saved.txt", import.meta.url), String(args?.payload?.text));
    return { saved: true };
  });
  ctx.commands.view("read", () => ({ type: "detail", markdown: "notes" }));
}
`;

const HAND_HOST = `
export const inject = ["commands"];
export function apply(ctx) {
  let kept = "nothing";
  const payload = { type: "text/plain", text: "handed over" };
  const targets = {
    give: { plugin: "${NOTES}", command: "save" },
    show: { plugin: "${NOTES}", command: "read" },
    keep: { plugin: "${HAND}", command: "keep" },
    next: { plugin: "${HAND}", command: "own" },
  };
  ctx.commands.register("keep", (args) => void (kept = args.payload.text));
  ctx.commands.view("own", () => ({ type: "detail", markdown: kept }));
  const pushes = { read: targets.show, again: { command: "own" } };
  ctx.commands.onAction("own", ({ action }) => (pushes[action] ? { push: pushes[action] } : targets[action] ? { handoff: { payload, target: targets[action] } } : { message: "stayed" }));
}
`;

const pkg = (id, host, commands) => ({
  [`packages/${id}/package.json`]: manifest(id, { commands }),
  [`packages/${id}/icon.png`]: "",
  [`packages/${id}/host.mjs`]: host,
});

const title = (en) => ({ "zh-CN": en, en });
const accepts = ["text/plain"];

async function openApp(tier) {
  const space = workspace({
    ...pkg(NOTES, NOTES_HOST, [
      { id: "save", title: title("Save"), accepts },
      { id: "read", title: title("Read"), mode: "view", accepts },
    ]),
    ...pkg(HAND, HAND_HOST, [
      { id: "own", title: title("Own"), mode: "view", accepts },
      { id: "keep", title: title("Keep"), accepts },
    ]),
    "plugins.yml": config([
      { id: `"${NOTES}"`, name: "./notes.mjs", extra: "  source: dev\n  path: ./packages/@ann/notes\n" },
      { id: `"${HAND}"`, name: "./hand.mjs", extra: "  source: manual\n" },
    ]),
  });
  cleanup.push(space.remove);
  const main = launch(space.dir, ["--tier", tier]);
  const ready = await main.next((message) => message.method === "ready");
  if (tier === "main") {
    assert.deepEqual(ready.params.restricted, [HAND]);
    const peer = await main.call("peer.issue");
    const restricted = launch(space.dir, ["--tier", "restricted", "--peer-port", String(peer.port), "--peer-token", peer.token]);
    await restricted.next((message) => message.method === "ready");
  }
  const call = await window(ready.params.windows.port, ready.params.windows.token);
  await eventually(async () => (await call("status")).find((plugin) => plugin.id === HAND)?.state === "running", "the hand-installed plugin to run");
  return { call, saved: join(space.dir, "packages", NOTES, "saved.txt") };
}

for (const [tier, where] of [["main", "its own restricted host"], ["all", "the single-process host"]]) {
  test(`a hand-installed plugin in ${where} hands a payload over to its own commands, never to another plugin's`, { timeout: 60_000 }, async () => {
    const { call, saved } = await openApp(tier);
    const commands = (method, params) => call("service.call", { service: "commands/v1", method, params });
    const own = { plugin: HAND, command: "own" };
    const { viewId, view } = await commands("view", own);
    assert.equal(view.markdown, "nothing");
    const act = (action) => commands("action", { ...own, viewId, action });

    assert.deepEqual(await act("stay"), { message: "stayed" });
    await assert.rejects(act("give"), OWN_ONLY);
    await assert.rejects(act("show"), OWN_ONLY);
    await assert.rejects(act("read"), OWN_ONLY);
    assert.deepEqual(await act("again"), { push: { command: "own" } });
    assert.equal(existsSync(saved), false);

    assert.deepEqual(await act("keep"), {});
    assert.equal((await commands("view", { ...own, viewId })).view.markdown, "handed over");
    const payload = { type: "text/plain", text: "handed over" };
    assert.deepEqual(await act("next"), { push: { ...own, args: { payload } } });

    await call("service.call", { service: "intents/v1", method: "dispatch", params: { plugin: NOTES, command: "save", payload } });
    assert.equal(existsSync(saved), true, "the same handoff works for Fuyu's own window");
  });
}
