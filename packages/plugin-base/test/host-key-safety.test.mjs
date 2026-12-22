import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { after, test } from "node:test";
import { KEYBINDINGS_FILE, startHost } from "@fuyu/plugin-base/host";
import { PEER_WINDOW } from "../src/protocol.mjs";
import { sanitizeRemotePayload } from "../src/app/extensionsHelpers.mjs";
import { cleanValues } from "../src/host/plugin-storage.mjs";
import { workspace } from "./workspace.mjs";

const cleanup = [];
after(async () => {
  for (const step of [...cleanup].reverse()) await step();
});

async function openHost() {
  const made = workspace({});
  cleanup.push(made.remove);
  const dataDir = join(made.dir, "data");
  const host = await startHost({ dir: dataDir });
  cleanup.push(() => host.stop());
  await host.settle();
  return { host, dataDir };
}

const fromSettings = (host, method, params) => host.serviceHub.callFromWindow({ service: "commands/v1", method, params }, "settings");

test("setKeybinding rejects prototype keys and leaves Object.prototype alone", async () => {
  const { host, dataDir } = await openHost();
  Object.defineProperty(Object.prototype, "fuyuProbe", { value: "kept", configurable: true, writable: true });
  try {
    for (const [plugin, command, keybinding] of [
      ["__proto__", "fuyuPolluted", "Alt+P"],
      ["__proto__", "fuyuProbe", null],
      ["constructor", "prototype", "Alt+P"],
      ["@ann/alpha", "__proto__", "Alt+P"],
      ["prototype", "go", "Alt+P"],
    ]) {
      await assert.rejects(fromSettings(host, "setKeybinding", { plugin, command, keybinding }), { code: "bad-params" }, `${plugin}/${command}`);
    }
    assert.equal({}.fuyuPolluted, undefined);
    assert.equal({}.fuyuProbe, "kept");
    assert.equal(typeof {}.hasOwnProperty, "function");
  } finally {
    delete Object.prototype.fuyuProbe;
    delete Object.prototype.fuyuPolluted;
  }

  await fromSettings(host, "setKeybinding", { plugin: "@ann/alpha", command: "go", keybinding: "Alt+G" });
  assert.deepEqual(JSON.parse(readFileSync(join(dataDir, KEYBINDINGS_FILE), "utf8")), { "@ann/alpha": { go: "Alt+G" } });
  await fromSettings(host, "setKeybinding", { plugin: "@ann/alpha", command: "go", keybinding: null });
  assert.deepEqual(JSON.parse(readFileSync(join(dataDir, KEYBINDINGS_FILE), "utf8")), {});
});

test("only Fuyu's own windows can change keybindings, and a hand-installed plugin only runs its own commands", async () => {
  const { host } = await openHost();
  const params = { plugin: "@ann/alpha", command: "go", keybinding: "Alt+G" };
  await assert.rejects(host.serviceHub.invoke("commands/v1", "setKeybinding", params, { plugin: "@ann/beta" }), { code: "forbidden" });
  await assert.rejects(host.serviceHub.callFromWindow({ service: "commands/v1", method: "setKeybinding", params }, "plugin-window-x", "@ann/beta"), { code: "forbidden" });
  await assert.rejects(host.serviceHub.callFromWindow({ service: "commands/v1", method: "setKeybinding", params }, PEER_WINDOW, "@ann/beta"), { code: "forbidden" });

  await assert.rejects(
    host.serviceHub.callFromWindow({ service: "commands/v1", method: "run", params: { plugin: "@ann/alpha", command: "go" } }, PEER_WINDOW, "@ann/beta"),
    { code: "forbidden" },
  );
  await assert.rejects(
    host.serviceHub.callFromWindow({ service: "commands/v1", method: "run", params: { plugin: "@ann/beta", command: "go" } }, PEER_WINDOW, "@ann/beta"),
    { code: "not-running" },
  );
  await assert.rejects(host.serviceHub.invoke("commands/v1", "run", { plugin: "@ann/alpha", command: "go" }, { plugin: "@ann/beta" }), { code: "not-running" });
});

test("plugin data keeps a __proto__ key as plain data instead of a prototype", () => {
  const payload = JSON.parse('{"__proto__":{"confirmed":true},"nested":{"__proto__":{"x":1}}}');

  const stored = cleanValues(payload);
  assert.equal(Object.getPrototypeOf(stored), Object.prototype);
  assert.equal(stored.confirmed, undefined);
  assert.deepEqual(Object.keys(stored).sort(), ["__proto__", "nested"]);
  assert.equal(Object.getPrototypeOf(stored.nested), Object.prototype);
  assert.equal(JSON.stringify(stored), '{"__proto__":{"confirmed":true},"nested":{"__proto__":{"x":1}}}');

  const sent = sanitizeRemotePayload(payload);
  assert.equal(Object.getPrototypeOf(sent), Object.prototype);
  assert.equal(sent.confirmed, undefined);
  assert.equal(Object.hasOwn(sent, "__proto__"), true);
});
