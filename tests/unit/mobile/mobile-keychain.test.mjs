import assert from "node:assert/strict";
import { test } from "node:test";
import { keychainStore } from "../../../src/mobile/src/core/keychain.ts";

const groups = { shared: "TEAM.app.shared", own: "TEAM.app" };
const IDENTITY = "fuyu.identity.v1";

function fakeKeychain({ sharedBroken = false, sharedForgets = false } = {}) {
  const items = new Map();
  const id = (group, key) => `${group}|${key}`;
  const guard = (group) => {
    if (sharedBroken && group === groups.shared) throw new Error("missing entitlement");
  };
  const find = (key, group) => {
    if (group) return guard(group) ?? items.get(id(group, key)) ?? null;
    return items.get(id(groups.own, key)) ?? items.get(id(groups.shared, key)) ?? null;
  };
  return {
    items,
    getItem: (key, options) => find(key, options?.accessGroup),
    getItemAsync: async (key, options) => find(key, options?.accessGroup),
    setItemAsync: async (key, value, options) => {
      const group = options?.accessGroup ?? groups.own;
      guard(group);
      if (sharedForgets && group === groups.shared) return;
      items.set(id(group, key), value);
    },
    deleteItemAsync: async (key, options) => {
      for (const group of options?.accessGroup ? [options.accessGroup] : [groups.own, groups.shared]) {
        guard(group);
        items.delete(id(group, key));
      }
    },
  };
}

const where = (api, key) => [...api.items.keys()].filter((item) => item.endsWith(`|${key}`)).map((item) => item.split("|")[0]);

test("pairing data written by the old app moves to the shared group on first read and keeps its value", async () => {
  const api = fakeKeychain();
  for (const key of [IDENTITY, "fuyu.device.v1", "fuyu.paired.v2"]) api.items.set(`${groups.own}|${key}`, `old ${key}`);
  const store = keychainStore(api, 1, groups);
  for (const key of [IDENTITY, "fuyu.device.v1", "fuyu.paired.v2"]) {
    assert.equal(await store.read(key), `old ${key}`);
    assert.deepEqual(where(api, key), [groups.shared]);
    assert.equal(await store.read(key), `old ${key}`);
    assert.equal(store.readNow(key), `old ${key}`);
  }
});

test("the old copy stays when the shared copy cannot be written or read back", async () => {
  for (const broken of [{ sharedBroken: true }, { sharedForgets: true }]) {
    const api = fakeKeychain(broken);
    api.items.set(`${groups.own}|${IDENTITY}`, "identity");
    const store = keychainStore(api, 1, groups);
    assert.equal(await store.read(IDENTITY), "identity");
    assert.equal(store.readNow(IDENTITY), "identity");
    assert.deepEqual(where(api, IDENTITY), [groups.own]);
  }
});

test("writes go to the shared group and drop the stale copy, or stay in the app group without the entitlement", async () => {
  const api = fakeKeychain();
  api.items.set(`${groups.own}|${IDENTITY}`, "old");
  await keychainStore(api, 1, groups).write(IDENTITY, "new");
  assert.deepEqual(where(api, IDENTITY), [groups.shared]);
  assert.equal(api.items.get(`${groups.shared}|${IDENTITY}`), "new");

  const locked = fakeKeychain({ sharedBroken: true });
  await keychainStore(locked, 1, groups).write(IDENTITY, "value");
  assert.deepEqual(where(locked, IDENTITY), [groups.own]);
});

test("only the pairing keys are shared, and removing one clears every copy", async () => {
  const api = fakeKeychain();
  const store = keychainStore(api, 1, groups);
  await store.write("fuyu.link.v1", "settings");
  assert.deepEqual(where(api, "fuyu.link.v1"), [groups.own]);
  await store.write(IDENTITY, "identity");
  api.items.set(`${groups.own}|${IDENTITY}`, "leftover");
  await store.remove(IDENTITY);
  assert.deepEqual(where(api, IDENTITY), []);
});

test("without shared groups, as on Android or an old build, nothing changes", async () => {
  const api = fakeKeychain();
  const store = keychainStore(api, 1, null);
  await store.write(IDENTITY, "identity");
  assert.equal(await store.read(IDENTITY), "identity");
  assert.deepEqual(where(api, IDENTITY), [groups.own]);
});

test("removing a shared key explicitly deletes both the shared and own access groups", async () => {
  const items = new Map([
    [`${groups.shared}|${IDENTITY}`, "shared-val"],
    [`${groups.own}|${IDENTITY}`, "own-val"],
  ]);
  const deleteCalls = [];
  const iosLikeApi = {
    getItem: () => null,
    getItemAsync: async () => null,
    setItemAsync: async () => undefined,
    deleteItemAsync: async (key, options) => {
      deleteCalls.push(options?.accessGroup ?? null);
      const target = options?.accessGroup ?? groups.own;
      items.delete(`${target}|${key}`);
    },
  };

  await keychainStore(iosLikeApi, 1, groups).remove(IDENTITY);
  assert.equal(items.size, 0);
  assert.ok(deleteCalls.includes(groups.shared));
  assert.ok(deleteCalls.includes(groups.own));
});
