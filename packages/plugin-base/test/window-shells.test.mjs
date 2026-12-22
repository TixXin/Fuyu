import assert from "node:assert/strict";
import { rmSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { connectHost } from "@fuyu/plugin-base/client";
import { CLOSE } from "@fuyu/plugin-base/protocol";
import { followShells } from "../src/host/window-shells.mjs";
import { eventually } from "./peer-harness.mjs";
import { cleanup, closeCodeFor, connect, open, startMain } from "./window-identity-harness.mjs";
import { until } from "./workspace.mjs";

const SKETCH = `import { existsSync } from "node:fs";
export const name = "sketch";
export const inject = ["clients"];
export async function apply(ctx) {
  ctx.clients.add("desktop", new URL("./sketch-window.js", import.meta.url).href);
  while (!existsSync(new URL("./go", import.meta.url))) await new Promise((resolve) => setTimeout(resolve, 10));
}
`;

const startSketch = () =>
  startMain(["painter"], {
    plugins: { sketch: SKETCH },
    files: { "sketch-window.js": "export function apply() {}\n", go: "" },
  });

test("turning a plugin off cuts off a window of it that is still open, and it gets no new token until it is on again", async () => {
  const { call } = await startSketch();
  const issue = (plugin) => call("window.issue", { plugin, windowId: "main" });
  const { result: issued } = await issue("sketch");
  const { result: other } = await issue("painter");
  const { connection } = await connect(issued, "plugin-window");
  const { connection: bystander } = await connect(other, "plugin-window");

  await call("bisect", { off: ["sketch"] });
  assert.ok(await until(() => connection.state !== "open"), "the window is disconnected");
  assert.equal(await closeCodeFor(issued.port, { token: issued.token, window: "plugin-window" }), CLOSE.badToken);
  assert.equal((await issue("sketch")).error?.code, "not-ready");
  assert.ok((await issue("nobody")).error);
  assert.equal(bystander.state, "open");

  await call("bisect", { off: [] });
  await eventually(async () => (await issue("sketch")).result, "the window to get a token again");
  const again = (await issue("sketch")).result;
  assert.notEqual(again.token, issued.token);
  await connect(again, "plugin-window");
});

test("the desktop widgets window hears that a plugin changed state when its interface files stay the same", async () => {
  const { call, space } = await startSketch();
  const states = [];
  const stateOf = (plugins) => plugins.find(({ id }) => id === "sketch")?.state;
  await call("bisect", { off: ["sketch"] });
  rmSync(join(space.dir, "go"));
  await call("bisect", { off: [] });
  await eventually(async () => stateOf((await call("status")).result) === "loading", "the plugin to start again");
  const { result: issued } = await call("window.issue", { window: "desktop", windowId: "desktop-widgets-0" });
  const connection = connectHost({ resolve: async () => issued, window: "desktop", open, onSnapshot: ({ plugins }) => states.push(stateOf(plugins)) });
  cleanup.push(() => connection.close());
  assert.ok(await until(() => states.length > 0));
  assert.equal(states.at(-1), "loading");
  space.write({ go: "" });
  assert.ok(await until(() => states.at(-1) === "running"), `the window last saw ${states.at(-1)}`);
});

test("a window with a bound token is left alone while only usage numbers move", () => {
  const sent = [];
  const windows = { revokeShells: () => sent.push("revoke"), refreshShells: () => sent.push("refresh") };
  const sketch = { id: "sketch", state: "running", displayName: "Sketch", icon: null, usage: { cpuMs: 1 } };
  const sync = followShells(windows, [sketch]);
  sync([{ ...sketch, usage: { cpuMs: 9 } }]);
  assert.deepEqual(sent, []);
  sync([{ ...sketch, state: "failed" }]);
  assert.deepEqual(sent, ["refresh", "revoke"], "the window hears the last state before it is cut off");
});

test("only a plugin that is off or no longer trusted loses its open windows, not one that is starting again", () => {
  const cutWhen = (next) => {
    let cut = null;
    const windows = { refreshShells() {}, revokeShells: (matches) => (cut = matches("sketch")) };
    followShells(windows, [{ id: "sketch", state: "running" }])(next);
    return cut;
  };
  for (const state of ["loading", "waiting", "unloading", "stopped", "failed", "dormant"]) assert.equal(cutWhen([{ id: "sketch", state }]), false, state);
  for (const state of ["disabled", "auto-disabled", "safe-mode", "bisect"]) assert.equal(cutWhen([{ id: "sketch", state }]), true, state);
  assert.equal(cutWhen([]), true, "removed");
  assert.equal(cutWhen([{ id: "sketch", state: "running", tier: "restricted" }]), true, "no longer trusted");
  assert.equal(cutWhen([{ id: "sketch", state: "running", heldClients: ["plugin-window"] }]), true, "interface held back");
});
