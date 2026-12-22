import assert from "node:assert/strict";
import { test } from "node:test";
import { MOBILE_GATEWAY_PLUGIN } from "@fuyu/plugin-services";
import { PASTE_PERMISSION, READ_PERMISSION, clipboardGrantAccess, requireClipboardGrant } from "../../../src/desktop/ui/features/clipboard/host/readGate.mjs";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");

function fakeCtx(entries, grants = {}) {
  const asked = [];
  return {
    asked,
    loader: { entries: () => entries.map((options) => ({ options })) },
    rust: {
      call: async (method, params) => {
        asked.push({ method, params });
        return grants[params.pluginId] ?? { computer: false, clipboardRead: false };
      },
    },
  };
}

const market = (id, permissions) => ({ id, [SOURCE]: { source: "market", declared: { permissions } } });

test("a third-party plugin reads clipboard history only after declaring clipboard:read and the user switching it on", async () => {
  const ctx = fakeCtx(
    [market("@demo/none", []), market("@demo/asks", [READ_PERMISSION]), market("@demo/granted", [READ_PERMISSION])],
    { "@demo/granted": { clipboardRead: true, computer: false } },
  );
  assert.equal(await clipboardGrantAccess(ctx, { plugin: "@demo/none" }, READ_PERMISSION), "undeclared");
  assert.equal(await clipboardGrantAccess(ctx, { plugin: "@demo/asks" }, READ_PERMISSION), "denied");
  assert.equal(await clipboardGrantAccess(ctx, { plugin: "@demo/granted" }, READ_PERMISSION), "allowed");
  await assert.rejects(requireClipboardGrant(ctx, { plugin: "@demo/none" }, READ_PERMISSION, "history"), { code: "permission-undeclared", data: { permission: READ_PERMISSION } });
  await assert.rejects(requireClipboardGrant(ctx, { plugin: "@demo/asks" }, READ_PERMISSION, "image"), (error) => error.code === "forbidden" && /settings/.test(error.message));
});

test("paste-and-enter needs the computer:control grant, and the read grant does not stand in for it", async () => {
  const ctx = fakeCtx(
    [market("@demo/reader", [READ_PERMISSION]), market("@demo/typist", [PASTE_PERMISSION])],
    { "@demo/reader": { clipboardRead: true, computer: false }, "@demo/typist": { clipboardRead: false, computer: true } },
  );
  assert.equal(await clipboardGrantAccess(ctx, { plugin: "@demo/reader" }, PASTE_PERMISSION), "undeclared");
  assert.equal(await clipboardGrantAccess(ctx, { plugin: "@demo/typist" }, PASTE_PERMISSION), "allowed");
  assert.equal(await clipboardGrantAccess(ctx, { plugin: "@demo/typist" }, READ_PERMISSION), "undeclared");
});

test("hand-installed, peer-window and unknown callers are refused; built-ins, Fuyu itself and the phone remote pass without a grant", async () => {
  const ctx = fakeCtx([
    { id: "@demo/manual", [TIER]: "restricted", [SOURCE]: { source: "manual", declared: { permissions: [READ_PERMISSION] } } },
    { id: "actions", [SOURCE]: { source: "builtin" } },
    { id: MOBILE_GATEWAY_PLUGIN, [SOURCE]: { source: "builtin" } },
  ]);
  assert.equal(await clipboardGrantAccess(ctx, { plugin: "@demo/manual" }, READ_PERMISSION), "restricted");
  assert.equal(await clipboardGrantAccess(ctx, { window: "peer" }, READ_PERMISSION), "restricted");
  assert.equal(await clipboardGrantAccess(ctx, { plugin: "@demo/ghost" }, READ_PERMISSION), "unknown");
  assert.equal(await clipboardGrantAccess(ctx, { plugin: "actions" }, PASTE_PERMISSION), "allowed");
  assert.equal(await clipboardGrantAccess(ctx, { plugin: MOBILE_GATEWAY_PLUGIN }, READ_PERMISSION), "allowed");
  assert.equal(await clipboardGrantAccess(ctx, {}, READ_PERMISSION), "allowed");
  assert.deepEqual(ctx.asked, []);
  await assert.rejects(requireClipboardGrant(ctx, { plugin: "@demo/manual" }, READ_PERMISSION, "history"), (error) => error.code === "forbidden" && /installed by hand/.test(error.message));
});
