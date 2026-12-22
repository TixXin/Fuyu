import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { registerHooks } from "node:module";
import { test } from "node:test";
import { createIdentity, derivePushKey, toBase64Url } from "../../../packages/mobile-client/src/index.mjs";
import { loadPhone, secureStore } from "./phoneRuntime.mjs";

const native = { saved: [], fail: false, cleared: 0, failClear: false };
globalThis.__fuyuPushNative = {
  setPushKeys(json) {
    if (native.fail) throw new Error("Keychain error -34018");
    native.saved.push(JSON.parse(json));
  },
  clearPushKeys() {
    if (native.failClear) throw new Error("Keychain error -34018");
    native.cleared += 1;
  },
};
registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier === "expo") return { url: "fuyu-push-native:expo", shortCircuit: true };
    return nextResolve(specifier, context);
  },
  load(url, context, nextLoad) {
    if (url === "fuyu-push-native:expo") return { format: "module", source: 'export const requireOptionalNativeModule = (name) => (name === "FuyuPush" ? globalThis.__fuyuPushNative : null);', shortCircuit: true };
    return nextLoad(url, context);
  },
});
await loadPhone();
const { syncPushKeys, resyncPushKeys } = await import("../../../src/mobile/src/core/pushKeys.ts");
const { prefsStore } = await import("../../../src/mobile/src/push/prefs.ts");
const { ensureIdentity } = await import("../../../src/mobile/src/core/identity.ts");

const never = () => assert.fail("the list is already known");
const root = new URL("../../../src/mobile/targets/", import.meta.url);

test("while the paired list has not been read, the saved push keys are left alone", async () => {
  const locked = async () => {
    throw new Error("keychain locked");
  };
  assert.equal((await resyncPushKeys(locked)).ok, false);
  assert.deepEqual([native.saved.length, native.cleared], [0, 0]);
  const desk = await createIdentity();
  assert.equal((await resyncPushKeys(async () => [{ desktop: { id: "desk-late", publicKey: desk.publicKey, name: "Late" } }])).ok, true);
  assert.deepEqual(native.saved.at(-1).desktops.map((item) => item.id), ["desk-late"]);
});

test("the app hands the extensions one push key per computer and never the identity key", async () => {
  secureStore.clear();
  const desk = await createIdentity();
  assert.equal(await syncPushKeys([{ desktop: { id: "desk-1", publicKey: desk.publicKey, name: "Desk" } }]), true);
  const saved = native.saved.at(-1);
  const identity = await ensureIdentity();
  assert.deepEqual(Object.keys(saved).sort(), ["desktops", "deviceId", "hideBody"]);
  assert.deepEqual(saved.desktops, [{ id: "desk-1", key: toBase64Url(await derivePushKey(identity.keys.privateKey, desk.publicKey)) }]);
  assert.equal(saved.hideBody, false);
  assert.equal(JSON.stringify(saved).includes(identity.privateJwk.d), false);
});

test("the hide content switch reaches the extensions with the same keys, and a failed save is reported", async () => {
  const before = native.saved.at(-1).desktops;
  await prefsStore.update({ hideBody: true });
  assert.deepEqual(await resyncPushKeys(never), { ok: true, hidden: true });
  assert.equal(native.saved.at(-1).hideBody, true);
  assert.deepEqual(native.saved.at(-1).desktops, before);
  native.fail = true;
  await prefsStore.update({ hideBody: false });
  assert.deepEqual(await resyncPushKeys(never), { ok: false, hidden: true });
  native.fail = false;
  assert.deepEqual(await resyncPushKeys(never), { ok: true, hidden: false });
});

test("when hiding cannot be saved the keys are removed so no content shows, and if that fails too it is reported as still shown", async () => {
  native.fail = true;
  native.failClear = true;
  await prefsStore.update({ hideBody: true });
  assert.deepEqual(await resyncPushKeys(never), { ok: false, hidden: false });
  native.failClear = false;
  assert.deepEqual(await resyncPushKeys(never), { ok: true, hidden: true });
  assert.equal(native.cleared, 1);
  native.fail = false;
});

test("no iOS extension source reads the identity, the device record or the paired list", () => {
  for (const target of ["notify", "live"]) {
    const folder = new URL(`${target}/`, root);
    for (const name of readdirSync(folder).filter((item) => item.endsWith(".swift"))) {
      const source = readFileSync(new URL(name, folder), "utf8");
      for (const key of ["fuyu.identity", "fuyu.device", "fuyu.paired", "privateJwk"]) assert.equal(source.includes(key), false, `${target}/${name} mentions ${key}`);
    }
  }
});
