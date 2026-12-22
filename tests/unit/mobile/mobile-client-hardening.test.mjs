import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { test } from "node:test";
import { createIdentity, encodePairing } from "../../../packages/mobile-client/src/index.mjs";
import { loadPhone, secureStore } from "./phoneRuntime.mjs";

const require = createRequire(import.meta.url);
const hardening = require("../../../src/mobile/plugins/withAndroidHardening.cjs");
const { loadWebIdentity } = await import("../../../src/mobile/src/core/webIdentity.ts");
const { indexedDbVault } = await import("../../../src/mobile/src/core/webKeyVault.ts");
const { offlineNotice, sharedOfflineNotice } = await import("../../../src/mobile/src/core/offlineNotice.ts");
const { webOriginProblem } = await import("../../../src/mobile/src/core/webOrigin.ts");
const { externalPath } = await import("../../../src/mobile/src/core/externalLinks.ts");
const { cleartextAllowed } = await import("../../../src/mobile/src/core/localCleartext.ts");
const { candidatesOf } = await import("../../../src/mobile/src/core/link.ts");
const { confirmSensitiveAction } = await import("../../../src/mobile/src/ui/approvals/biometricGate.ts");
const { shouldCoverApp } = await import("../../../src/mobile/src/ui/privacyCover.ts");
const { startShelfCleanup } = await import("../../../src/mobile/src/core/shelfCleanup.ts");
const { findDevMenuMarkers } = await import("../../../scripts/mobile/release-lib.mjs");
const { Connection } = await loadPhone();
const { errorKey } = await import("../../../src/mobile/src/core/useConnection.ts");

function memoryVault({ failAdd = false, saved = null } = {}) {
  let failGet = false;
  return {
    get saved() {
      return saved;
    },
    failReads(on) {
      failGet = on;
    },
    get: async () => {
      if (failGet) throw new Error("connection lost");
      return saved;
    },
    add: async (record) => {
      if (failAdd) throw new Error("quota");
      if (saved) throw new Error("already there");
      saved = record;
    },
  };
}

function legacyStore(value) {
  let current = value;
  return {
    get current() {
      return current;
    },
    read: () => current,
    remove: () => {
      current = null;
    },
  };
}

async function sharedSecret(privateKey, peerPublicKey) {
  const bits = await crypto.subtle.deriveBits({ name: "ECDH", public: peerPublicKey }, privateKey, 256);
  return Buffer.from(bits).toString("hex");
}

test("a web identity from an older build moves into a non-exportable key and leaves localStorage", async () => {
  const old = await createIdentity();
  const peer = await createIdentity();
  const vault = memoryVault();
  const legacy = legacyStore({ publicKey: old.publicKey, privateJwk: old.privateJwk });

  const identity = await loadWebIdentity(vault, legacy);

  assert.equal(identity.publicKey, old.publicKey);
  assert.equal(identity.privateJwk, undefined);
  assert.equal(identity.keys.privateKey.extractable, false);
  assert.equal(legacy.current, null);
  assert.equal(vault.saved.publicKey, old.publicKey);
  await assert.rejects(crypto.subtle.exportKey("jwk", vault.saved.privateKey));
  assert.equal(await sharedSecret(identity.keys.privateKey, peer.keys.publicKey), await sharedSecret(old.keys.privateKey, peer.keys.publicKey));

  const again = await loadWebIdentity(vault, legacyStore(null));
  assert.equal(again.publicKey, old.publicKey);
  assert.equal(again.keys.privateKey, vault.saved.privateKey);
});

test("a new web identity is generated non-exportable and a leftover legacy copy is cleared once the vault has the key", async () => {
  const vault = memoryVault();
  const fresh = await loadWebIdentity(vault, legacyStore(null));
  assert.equal(fresh.keys.privateKey.extractable, false);
  assert.equal(fresh.privateJwk, undefined);
  await assert.rejects(crypto.subtle.exportKey("pkcs8", fresh.keys.privateKey));

  const stale = await createIdentity();
  const leftover = legacyStore({ publicKey: stale.publicKey, privateJwk: stale.privateJwk });
  const loaded = await loadWebIdentity(vault, leftover);
  assert.equal(loaded.publicKey, fresh.publicKey);
  assert.equal(leftover.current, null);
});

test("when the vault cannot store the key, the legacy copy stays so the pairing is not lost", async () => {
  const old = await createIdentity();
  const legacy = legacyStore({ publicKey: old.publicKey, privateJwk: old.privateJwk });
  const identity = await loadWebIdentity(memoryVault({ failAdd: true }), legacy);
  assert.equal(identity.publicKey, old.publicKey);
  assert.equal(identity.keys.privateKey.extractable, false);
  assert.notEqual(legacy.current, null);
});

test("a failed read of the web key reports an error, keeps the saved key and works again on retry", async () => {
  const vault = memoryVault();
  const first = await loadWebIdentity(vault, legacyStore(null));
  const kept = vault.saved;
  vault.failReads(true);
  await assert.rejects(loadWebIdentity(vault, legacyStore(null)), { code: "WEB_KEY_UNREADABLE" });
  assert.equal(vault.saved, kept);
  vault.failReads(false);
  assert.equal((await loadWebIdentity(vault, legacyStore(null))).publicKey, first.publicKey);

  const damaged = { publicKey: first.publicKey };
  const broken = memoryVault({ saved: damaged });
  await assert.rejects(loadWebIdentity(broken, legacyStore(null)), { code: "WEB_KEY_UNREADABLE" });
  assert.equal(broken.saved, damaged);
});

test("a browser that cannot keep the web key says so instead of handing out a throwaway identity", async () => {
  await assert.rejects(loadWebIdentity(memoryVault({ failAdd: true }), legacyStore(null)), { code: "WEB_KEY_NOT_KEPT" });
  await assert.rejects(loadWebIdentity(indexedDbVault(), legacyStore(null)), { code: "WEB_KEY_NOT_KEPT" });
  for (const code of ["WEB_KEY_UNREADABLE", "WEB_KEY_NOT_KEPT"]) assert.equal(errorKey(code), `err${code}`);
});

test("a private window that refuses IndexedDB is told the key cannot be kept, other open failures can be retried", async (t) => {
  const before = Object.getOwnPropertyDescriptor(globalThis, "indexedDB");
  t.after(() => {
    if (before) Object.defineProperty(globalThis, "indexedDB", before);
    else delete globalThis.indexedDB;
  });
  const refuse = (name) => ({
    open() {
      const request = { error: new DOMException("refused", name) };
      queueMicrotask(() => request.onerror());
      return request;
    },
  });
  const throws = { open: () => { throw new DOMException("refused", "SecurityError"); } };
  for (const [factory, code] of [
    [refuse("SecurityError"), "WEB_KEY_NOT_KEPT"],
    [refuse("InvalidStateError"), "WEB_KEY_NOT_KEPT"],
    [throws, "WEB_KEY_NOT_KEPT"],
    [refuse("UnknownError"), "WEB_KEY_UNREADABLE"],
  ]) {
    Object.defineProperty(globalThis, "indexedDB", { configurable: true, value: factory });
    await assert.rejects(loadWebIdentity(indexedDbVault(), legacyStore(null)), { code });
  }
});

test("a saved web key with a damaged public half is unreadable, and the old copy is kept until the new one works", async () => {
  const good = memoryVault();
  await loadWebIdentity(good, legacyStore(null));
  for (const publicKey of ["", "AAAA", "%%%"]) {
    const vault = memoryVault({ saved: { ...good.saved, publicKey } });
    await assert.rejects(loadWebIdentity(vault, legacyStore(null)), { code: "WEB_KEY_UNREADABLE" });
    const old = await createIdentity();
    const legacy = legacyStore({ publicKey: old.publicKey, privateJwk: old.privateJwk });
    assert.equal((await loadWebIdentity(vault, legacy)).publicKey, old.publicKey);
    assert.notEqual(legacy.current, null);
  }
});

test("a web key problem is named on the pages for several computers too, ahead of relay and removed-phone notices", () => {
  const computer = (error, state = "offline") => ({ state, error });
  for (const code of ["WEB_KEY_UNREADABLE", "WEB_KEY_NOT_KEPT"]) {
    const notice = { titleKey: "webKeyTitle", bodyKey: `err${code}` };
    assert.deepEqual(offlineNotice(code), notice);
    assert.deepEqual(sharedOfflineNotice([computer("ROOM_FULL"), computer(code)], 0), notice);
    assert.deepEqual(sharedOfflineNotice([computer("NOT_PAIRED"), computer(code)], 1), notice);
  }
  assert.equal(sharedOfflineNotice([computer("ROOM_FULL"), computer("TIMEOUT")], 0).bodyKey, "relayErrDevices");
  assert.equal(sharedOfflineNotice([computer("ROOM_FULL"), computer("NOT_PAIRED")], 1), null);
  assert.equal(offlineNotice("TIMEOUT"), null);
});

test("two tabs opened for the first time end up with the same web identity", async () => {
  const vault = memoryVault();
  const [one, two] = await Promise.all([loadWebIdentity(vault, legacyStore(null)), loadWebIdentity(vault, legacyStore(null))]);
  assert.equal(one.publicKey, two.publicKey);
  assert.equal(one.publicKey, vault.saved.publicKey);
});

test("the web app refuses to share an origin with the website", () => {
  for (const host of ["fuyu.tix.xin", "FUYU.TIX.XIN.", "www.fuyu.tix.xin", "tix.xin", "www.tix.xin"]) {
    assert.equal(webOriginProblem({ hostname: host }), "WEB_SHARED_ORIGIN", host);
  }
  for (const host of ["remote.fuyu.tix.xin", "localhost", "192.168.1.5", "my-relay.example.com"]) {
    assert.equal(webOriginProblem({ hostname: host }), null, host);
  }
  assert.equal(webOriginProblem(undefined), null);
});

test("pairing on a page served from the website origin stops before touching the identity", async (t) => {
  secureStore.clear();
  const desk = await createIdentity();
  const code = encodePairing({
    desktop: { id: "desk-shared-origin", publicKey: desk.publicKey, name: "Desk" },
    endpoints: { lan: [], tailscale: [], relay: { url: "wss://relay.example.com/ws", room: "room-shared-origin" } },
    token: "token-shared-origin",
    expiresAt: Date.now() + 60_000,
  });
  const before = Object.getOwnPropertyDescriptor(globalThis, "location");
  Object.defineProperty(globalThis, "location", { configurable: true, value: { hostname: "fuyu.tix.xin", protocol: "https:" } });
  t.after(() => {
    if (before) Object.defineProperty(globalThis, "location", before);
    else delete globalThis.location;
  });
  const phone = new Connection();
  await phone.load();
  assert.equal(await phone.pair(code), false);
  assert.equal(phone.snapshot().pairError, "WEB_SHARED_ORIGIN");
  assert.equal(secureStore.has("fuyu.identity.v1"), false);
});

test("links from other apps only reach the home screen or the push landing page", () => {
  assert.equal(externalPath("fuyu://push?desktopId=desk-12345678&screen=session"), "fuyu://push?desktopId=desk-12345678&screen=session");
  assert.equal(externalPath("fuyu:///push?desktopId=desk-12345678"), "fuyu:///push?desktopId=desk-12345678");
  assert.equal(externalPath("fuyu:///?demo=found"), "fuyu:///?demo=found");
  assert.equal(externalPath("fuyu://"), "fuyu://");
  for (const blocked of [
    "fuyu://session?provider=claude&sessionId=x&title=t&cwd=/tmp",
    "fuyu:///session?sessionId=x",
    "fuyu://new-session?desktopId=desk-12345678",
    "fuyu://desktop",
    "fuyu://push/../session",
    "fuyu://%70ush",
    "com.tixxin.fuyu.mobile://session?title=x",
    "/session?title=x",
    "fuyu:session",
  ]) {
    assert.equal(externalPath(blocked), "/", blocked);
  }
});

test("plain ws:// is only used for local and Tailscale addresses on every path", () => {
  assert.equal(cleartextAllowed("ws://192.168.1.5:47331/ws"), true);
  assert.equal(cleartextAllowed("ws://100.64.0.2:47331/ws"), true);
  assert.equal(cleartextAllowed("wss://relay.example.com/ws"), true);
  assert.equal(cleartextAllowed("ws://relay.example.com/ws"), false);
  assert.equal(cleartextAllowed("ws://203.0.113.10:8787/ws"), false);
  assert.equal(cleartextAllowed("not a url"), false);

  const endpoints = {
    lan: ["ws://192.168.1.5:47331/ws", "ws://203.0.113.10:47331/ws"],
    tailscale: ["ws://100.64.0.2:47331/ws"],
    relay: { url: "ws://relay.example.com/ws", room: "room-1" },
  };
  const urls = candidatesOf(endpoints, { mode: "auto", relayUrl: "", accessCode: "" }, "wifi").map((candidate) => candidate.url);
  assert.deepEqual(urls.sort(), ["ws://100.64.0.2:47331/ws", "ws://192.168.1.5:47331/ws"]);
});

test("sensitive actions ask once per foreground visit when the switch is on", async () => {
  let unlocked = false;
  let asks = 0;
  let answer = false;
  const confirm = (overrides = {}) =>
    confirmSensitiveAction({
      isEnabled: () => true,
      isDemo: () => false,
      isUnlocked: () => unlocked,
      authenticate: async () => {
        asks += 1;
        return answer;
      },
      markUnlocked: () => {
        unlocked = true;
      },
      ...overrides,
    });
  assert.equal(await confirm(), false);
  assert.equal(unlocked, false);
  answer = true;
  assert.equal(await confirm(), true);
  assert.equal(await confirm(), true);
  assert.equal(asks, 2);
  unlocked = false;
  assert.equal(await confirm({ isEnabled: () => false }), true);
  assert.equal(await confirm({ isDemo: () => true }), true);
  assert.equal(asks, 2);
});

test("iOS is covered whenever it leaves the foreground, except under its own Face ID prompt; Android relies on the secure flag", () => {
  assert.equal(shouldCoverApp("ios", "inactive", false), true);
  assert.equal(shouldCoverApp("ios", "background", false), true);
  assert.equal(shouldCoverApp("ios", "active", false), false);
  assert.equal(shouldCoverApp("ios", "inactive", true), false);
  assert.equal(shouldCoverApp("android", "background", false), false);
  assert.equal(shouldCoverApp("web", "background", false), false);
});

test("files fetched from computers are cleared at start and when the last computer is removed", () => {
  let clears = 0;
  let paired = 2;
  let listener = null;
  const stop = startShelfCleanup({
    clear: () => {
      clears += 1;
    },
    onForget: (next) => {
      listener = next;
      return () => {
        listener = null;
      };
    },
    pairedCount: () => paired,
  });
  assert.equal(clears, 1);
  paired = 1;
  listener();
  assert.equal(clears, 1);
  paired = 0;
  listener();
  assert.equal(clears, 2);
  stop();
  assert.equal(listener, null);
});

test("the Android manifest no longer carries the ignored cleartext flag and release scans catch dev leftovers", () => {
  const manifest = { manifest: { application: [{ $: { "android:usesCleartextTraffic": "true" } }] } };
  hardening.applyAndroidHardeningManifest(manifest);
  const attrs = manifest.manifest.application[0].$;
  assert.equal(Object.hasOwn(attrs, "android:usesCleartextTraffic"), false);
  assert.equal(attrs["android:networkSecurityConfig"], "@xml/fuyu_network_security_config");
  assert.equal(findDevMenuMarkers(JSON.stringify({ NSBonjourServices: ["_fuyu-remote._tcp", "_expo._tcp"] })).length, 1);
  assert.deepEqual(findDevMenuMarkers(JSON.stringify({ NSBonjourServices: ["_fuyu-remote._tcp"] })), []);
});
