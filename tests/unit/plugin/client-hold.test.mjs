import assert from "node:assert/strict";
import test from "node:test";
import { createClientHold } from "../../../src/desktop/ui/features/plugin-kernel/clientHold.ts";

const client = (plugin, token, window = "desktop") => ({ id: `${plugin}#${window}`, plugin, window, path: `${plugin}/w.js`, version: "1", token });
const ids = (entries) => entries.map(({ plugin, token }) => `${plugin}:${token}`);

function hold(options = {}) {
  let fire = null;
  let expired = 0;
  const made = createClientHold({
    ...options,
    onExpire: () => (expired += 1),
    schedule: (run) => {
      fire = run;
      return () => (fire = null);
    },
  });
  return { made, expire: () => fire?.(), waiting: () => fire !== null, expired: () => expired };
}

test("after a host restart a plugin that is still starting keeps its old interface until the new host lists it", () => {
  const { made, waiting } = hold();
  const points = { "ann.card/v1": { owner: "@ann/clock", surface: "desktop" }, "bob.card/v1": { owner: "@bob/gone", surface: "desktop" } };
  made.reconnected([client("@ann/clock", "old"), client("todos", "old"), client("@bob/gone", "old")], points);
  made.plugins([{ id: "@ann/clock", state: "loading" }, { id: "todos", state: "running" }], true);
  assert.deepEqual(ids(made.with([client("todos", "new")], [])), ["todos:new", "@ann/clock:old"]);
  assert.deepEqual(Object.keys(made.slotPoints({})), ["ann.card/v1"]);

  assert.deepEqual(ids(made.with([client("todos", "new"), client("@ann/clock", "new")], [])), ["todos:new", "@ann/clock:new"]);
  assert.deepEqual(made.slotPoints({}), {});
  assert.equal(waiting(), false);
});

test("an old interface goes away as soon as the new host says its plugin will not run", () => {
  for (const state of ["disabled", "failed", "safe-mode", "auto-disabled"]) {
    const { made } = hold();
    made.reconnected([client("@ann/clock", "old")], {});
    assert.equal(made.plugins([{ id: "@ann/clock", state }], true), true);
    assert.deepEqual(made.with([], []), [], state);
  }
  const { made } = hold();
  made.reconnected([client("@ann/clock", "old")], {});
  assert.deepEqual(made.with([], [{ plugin: "@ann/clock", displayName: null, icon: null, windows: ["desktop"], slots: [] }]), []);
});

test("an old interface goes away when the new host holds back the interface of its plugin", () => {
  for (const [held, over] of [[true, { tier: "restricted" }], [true, { heldClients: ["desktop"] }], [false, { tier: "worker", heldClients: [] }]]) {
    const { made } = hold();
    made.reconnected([client("@ann/clock", "old")], {});
    assert.equal(made.plugins([{ id: "@ann/clock", state: "loading", ...over }], true), held);
    assert.equal(made.with([], []).length, held ? 0 : 1, JSON.stringify(over));
  }
});

test("an old interface does not outlive the time limit when its plugin never comes back", () => {
  const { made, expire, expired } = hold();
  made.reconnected([client("@ann/clock", "old")], {});
  made.plugins([], false);
  assert.deepEqual(ids(made.with([], [])), ["@ann/clock:old"]);
  expire();
  assert.equal(expired(), 1);
  assert.deepEqual(made.with([], []), []);
});

test("a plugin window keeps the old interface past the time limit for as long as its plugin is loading", () => {
  const { made, expire, expired, waiting } = hold({ waitWhileLoading: true });
  made.reconnected([client("@ann/clock", "old", "plugin-window"), client("@bob/card", "old", "plugin-window")], {});
  made.plugins([{ id: "@ann/clock", state: "loading" }, { id: "@bob/card", state: "running" }], false);
  expire();
  assert.equal(expired(), 1);
  assert.deepEqual(ids(made.with([], [])), ["@ann/clock:old"]);
  expire();
  assert.equal(waiting(), true);
  assert.deepEqual(ids(made.with([], [])), ["@ann/clock:old"]);
  made.plugins([{ id: "@ann/clock", state: "running" }], false);
  expire();
  assert.equal(expired(), 2);
  assert.deepEqual(made.with([], []), []);
});
