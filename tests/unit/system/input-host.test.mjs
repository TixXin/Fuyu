import assert from "node:assert/strict";
import { test } from "node:test";
import { normalizeKeyTap, normalizeTypedText, provideInputService } from "../../../src/desktop/ui/features/device-events/host/inputHost.mjs";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");

function makeEntry(id, { permissions = [], tier = "main" } = {}) {
  return { fork: {}, options: { id, [SOURCE]: { source: "market", declared: { permissions } }, ...(tier === "restricted" ? { [TIER]: "restricted" } : {}) } };
}

function createFakeHost(rustHandlers = {}) {
  const calls = [];
  let impl = null;
  const entries = [makeEntry("@a/none"), makeEntry("@a/typer", { permissions: ["input:simulate"] }), makeEntry("@a/hand", { permissions: ["input:simulate"], tier: "restricted" })];
  provideInputService({
    loader: { entries: () => entries },
    rust: {
      call: async (method, params) => {
        calls.push({ method, params });
        if (rustHandlers[method]) return rustHandlers[method](params);
        return { ok: true };
      },
    },
    services: { provide: (_def, provided) => ((impl = provided), {}) },
  });
  return { impl, calls };
}

const rejects = (run, code) => assert.rejects(Promise.resolve().then(run), { code });

test("input/v1 needs input:simulate, the host part and a market or trusted install", async () => {
  const { impl, calls } = createFakeHost();
  await rejects(() => impl.typeText({ text: "hi" }, { plugin: "@a/none" }), "permission-undeclared");
  await rejects(() => impl.typeText({ text: "hi" }, { plugin: "@a/hand" }), "forbidden");
  await rejects(() => impl.keyTap({ key: "enter" }, { plugin: "@a/typer", window: "island" }), "forbidden");
  await rejects(() => impl.keyTap({ key: "enter" }, { window: "settings" }), "forbidden");
  assert.deepEqual(await impl.typeText({ text: "你好" }, { plugin: "@a/typer" }), { ok: true });
  assert.deepEqual(await impl.keyTap({ key: "S", modifiers: ["meta", "meta"] }, { plugin: "@a/typer" }), { ok: true });
  assert.deepEqual(calls, [
    { method: "inputControl.typeText", params: { pluginId: "@a/typer", restricted: false, text: "你好" } },
    { method: "inputControl.keyTap", params: { pluginId: "@a/typer", restricted: false, key: "s", modifiers: ["meta"] } },
  ]);
});

test("input/v1 rejects keys, modifiers and text it does not send before reaching Rust", () => {
  assert.deepEqual(normalizeKeyTap({ key: "PageUp" }), { key: "pageUp", modifiers: [] });
  assert.throws(() => normalizeKeyTap({ key: "capslock" }), { code: "bad-params" });
  assert.throws(() => normalizeKeyTap({ key: "a", modifiers: ["hyper"] }), { code: "bad-params" });
  assert.throws(() => normalizeKeyTap({ key: "a", modifiers: "ctrl" }), { code: "bad-params" });
  assert.throws(() => normalizeTypedText({ text: "" }), { code: "bad-params" });
  assert.throws(() => normalizeTypedText({ text: "a".repeat(2001) }), { code: "bad-params" });
  assert.equal(normalizeTypedText({ text: "😀".repeat(2000) }), "😀".repeat(2000));
});

test("input/v1 reports the grant only to declared, trusted plugins and keeps Rust's guard codes", async () => {
  const { impl } = createFakeHost({
    "systemControl.grantStatus": () => ({ input: true, computer: false }),
    "inputControl.typeText": () => {
      throw Object.assign(new Error("locked"), { code: "SCREEN_LOCKED" });
    },
  });
  assert.deepEqual(await impl.permissions(null, { plugin: "@a/typer" }), { declared: true, granted: true });
  assert.deepEqual(await impl.permissions(null, { plugin: "@a/none" }), { declared: false, granted: false });
  assert.deepEqual(await impl.permissions(null, { plugin: "@a/hand" }), { declared: true, granted: false });
  await rejects(() => impl.typeText({ text: "x" }, { plugin: "@a/typer" }), "SCREEN_LOCKED");
});
