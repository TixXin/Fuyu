import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { cleanup, eventually, launch, manifest, window } from "./peer-harness.mjs";
import { config, workspace } from "./workspace.mjs";

const NOTES = "@ann/notes";
const HAND = "@ann/hand";

const NOTES_HOST = `
import { writeFileSync } from "node:fs";
export const inject = ["commands"];
export function apply(ctx) {
  ctx.commands.register("save", (args) => {
    writeFileSync(new URL("./saved.txt", import.meta.url), String(args?.payload?.text));
    return { saved: true };
  });
}
`;

const HAND_HOST = `
export const inject = ["commands"];
export function apply(ctx) {
  ctx.commands.view("own", () => ({ type: "detail", markdown: "mine" }));
  ctx.commands.onAction("own", ({ action }) => {
    if (action === "stay") return { message: "stayed" };
    const payload = { type: "text/plain", text: "handed over" };
    return { handoff: { payload, target: { plugin: "${NOTES}", command: "save" } } };
  });
}
`;

const pkg = (id, host, commands) => ({
  [`packages/${id}/package.json`]: manifest(id, { commands }),
  [`packages/${id}/icon.png`]: "",
  [`packages/${id}/host.mjs`]: host,
});

test("a restricted plugin's action result cannot hand a payload over to another plugin's command", async () => {
  const space = workspace({
    ...pkg(NOTES, NOTES_HOST, [{ id: "save", title: { "zh-CN": "保存", en: "Save" }, accepts: ["text/plain"] }]),
    ...pkg(HAND, HAND_HOST, [{ id: "own", title: { "zh-CN": "自己的", en: "Own" }, mode: "view" }]),
    "plugins.yml": config([
      { id: `"${NOTES}"`, name: "./notes.mjs", extra: "  source: dev\n  path: ./packages/@ann/notes\n" },
      { id: `"${HAND}"`, name: "./hand.mjs", extra: "  source: manual\n" },
    ]),
  });
  cleanup.push(space.remove);
  const main = launch(space.dir, ["--tier", "main"]);
  const ready = await main.next((message) => message.method === "ready");
  assert.deepEqual(ready.params.restricted, [HAND]);
  const peer = await main.call("peer.issue");
  const restricted = launch(space.dir, ["--tier", "restricted", "--peer-port", String(peer.port), "--peer-token", peer.token]);
  await restricted.next((message) => message.method === "ready");
  const call = await window(ready.params.windows.port, ready.params.windows.token);
  await eventually(async () => (await call("status")).find((plugin) => plugin.id === HAND)?.state === "running", "the plugin to run in the restricted host");
  const commands = (method, params) => call("service.call", { service: "commands/v1", method, params });
  const opened = await commands("view", { plugin: HAND, command: "own" });
  const act = (action) => commands("action", { plugin: HAND, command: "own", viewId: opened.viewId, action });

  assert.deepEqual(await act("stay"), { message: "stayed" });
  await assert.rejects(act("give"), { code: "forbidden", message: /the restricted plugin host cannot call for/ });
  const saved = join(space.dir, "packages", NOTES, "saved.txt");
  assert.equal(existsSync(saved), false);

  const payload = { type: "text/plain", text: "from the app" };
  await call("service.call", { service: "intents/v1", method: "dispatch", params: { plugin: NOTES, command: "save", payload } });
  assert.equal(existsSync(saved), true, "the same handoff works for Fuyu's own window");
});
