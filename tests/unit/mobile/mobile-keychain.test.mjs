import assert from "node:assert/strict";
import { test } from "node:test";
import { keychainStore } from "../../../src/mobile/src/core/keychain.ts";

const groups = { shared: "TEAM.app.shared", own: "TEAM.app" };
const IDENTITY = "fuyu.identity.v1";
const PAIRING = [IDENTITY, "fuyu.device.v1", "fuyu.paired.v2"];

function fakeKeychain({ sharedBroken = false, sharedKeeps = false, ownBroken = false, ownForgets = false } = {}) {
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
      if (group === groups.own && ownBroken) throw new Error("own group rejected");
      if (group === groups.own && ownForgets) return;
      items.set(id(group, key), value);
    },
    deleteItemAsync: async (key, options) => {
      for (const group of options?.accessGroup ? [options.accessGroup] : [groups.own, groups.shared]) {
        guard(group);
        if (sharedKeeps && group === groups.shared) throw new Error("delete refused");
        items.delete(id(group, key));
      }
    },
  };
}

const where = (api, key) => [...api.items.keys()].filter((item) => item.endsWith(`|${key}`)).map((item) => item.split("|")[0]);

test("pairing data an older app shared with the extensions comes back to the app group on first read", async () => {
  const api = fakeKeychain();
  for (const key of PAIRING) api.items.set(`${groups.shared}|${key}`, `old ${key}`);
  const store = keychainStore(api, 1, groups);
  for (const key of PAIRING) {
    assert.equal(store.readNow(key), `old ${key}`);
    assert.equal(await store.read(key), `old ${key}`);
    assert.deepEqual(where(api, key), [groups.own]);
    assert.equal(await store.read(key), `old ${key}`);
    assert.equal(store.readNow(key), `old ${key}`);
  }
});

test("the shared copy wins over an older app copy, because that is where the last version wrote", async () => {
  const api = fakeKeychain();
  api.items.set(`${groups.own}|${IDENTITY}`, "stale");
  api.items.set(`${groups.shared}|${IDENTITY}`, "current");
  assert.equal(await keychainStore(api, 1, groups).read(IDENTITY), "current");
  assert.deepEqual(where(api, IDENTITY), [groups.own]);
  assert.equal(api.items.get(`${groups.own}|${IDENTITY}`), "current");
});

test("the shared copy stays when the app copy cannot be written or read back", async () => {
  for (const broken of [{ ownBroken: true }, { ownForgets: true }]) {
    const api = fakeKeychain(broken);
    api.items.set(`${groups.shared}|${IDENTITY}`, "identity");
    assert.equal(await keychainStore(api, 1, groups).read(IDENTITY), "identity");
    assert.deepEqual(where(api, IDENTITY), [groups.shared]);
  }
});

test("writes stay in the app group, with or without the shared entitlement", async () => {
  const api = fakeKeychain();
  api.items.set(`${groups.shared}|${IDENTITY}`, "old");
  await keychainStore(api, 1, groups).write(IDENTITY, "new");
  assert.deepEqual(where(api, IDENTITY), [groups.own]);
  assert.equal(api.items.get(`${groups.own}|${IDENTITY}`), "new");

  const locked = fakeKeychain({ sharedBroken: true });
  const store = keychainStore(locked, 1, groups);
  await store.write(IDENTITY, "value");
  assert.deepEqual(where(locked, IDENTITY), [groups.own]);
  assert.equal(await store.read(IDENTITY), "value");
});

test("a write is not undone by a shared copy that could not be deleted or by a read that is still moving it", async () => {
  const stuck = fakeKeychain({ sharedKeeps: true });
  stuck.items.set(`${groups.shared}|${IDENTITY}`, "old");
  const store = keychainStore(stuck, 1, groups);
  await store.write(IDENTITY, "new");
  assert.equal(await store.read(IDENTITY), "new");

  const api = fakeKeychain();
  api.items.set(`${groups.shared}|${IDENTITY}`, "old");
  const racing = keychainStore(api, 1, groups);
  const [seen] = await Promise.all([racing.read(IDENTITY), racing.write(IDENTITY, "new")]);
  assert.equal(seen, "old");
  assert.equal(await racing.read(IDENTITY), "new");
  assert.deepEqual(where(api, IDENTITY), [groups.own]);
});

test("removing a pairing key clears every copy and other keys never touch the shared group", async () => {
  const api = fakeKeychain();
  const store = keychainStore(api, 1, groups);
  await store.write("fuyu.link.v1", "settings");
  assert.deepEqual(where(api, "fuyu.link.v1"), [groups.own]);
  await store.write(IDENTITY, "identity");
  api.items.set(`${groups.shared}|${IDENTITY}`, "leftover");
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
