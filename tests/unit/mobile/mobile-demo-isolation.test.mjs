import assert from "node:assert/strict";
import { test } from "node:test";
import { loadPhone, secureStore } from "./phoneRuntime.mjs";

const { Connection, resumeLog } = await loadPhone();
const { isDemoMode, onDemoModeChange, setDemoMode } = await import("../../../src/mobile/src/core/demoGuard.ts");
const { DEMO_DESKTOP_ID } = await import("../../../src/mobile/src/core/demo/index.ts");
const { Outbox } = await import("../../../src/mobile/src/core/outbox.ts");
const { readJsonNowResult } = await import("../../../src/mobile/src/core/storage.ts");
const { language } = await import("../../../src/mobile/src/i18n/language.ts");
const { createPushController } = await import("../../../src/mobile/src/push/controller.ts");
const { createPrefsStore, DEFAULT_PREFS } = await import("../../../src/mobile/src/push/prefs.ts");
const {
  createBiometricSettingStore,
  interpretBiometricSetting,
  toggleBiometricSetting,
  wrapDecideWithBiometric,
} = await import("../../../src/mobile/src/ui/approvals/biometricGate.ts");
const { desktopJelly, jellyLook } = await import("../../../src/mobile/src/ui/jelly/useJellyLook.ts");
const { grantCloudSpeechConsent, hasCloudSpeechConsent } = await import("../../../src/mobile/src/ui/session/speechNative.ts");

function snapshotStore() {
  return Object.fromEntries([...secureStore.entries()].sort(([a], [b]) => a.localeCompare(b)));
}

test("entering and exiting demo isolates every real persistent setting and store", async (t) => {
  secureStore.clear();
  setDemoMode(false);
  secureStore.set("fuyu.biometricApproval.v1", JSON.stringify("on"));
  secureStore.set("fuyu.lang.v1", JSON.stringify("zh"));
  secureStore.set("fuyu.jelly.v1", JSON.stringify("pixel"));
  secureStore.set("fuyu.jelly.desktop.v1", JSON.stringify("classic"));
  secureStore.set("fuyu.link.v1", JSON.stringify({ mode: "auto", relayUrl: "", accessCode: "" }));
  secureStore.set("fuyu.device.v1", JSON.stringify({ id: "phone-real-1", name: "Real Phone" }));
  secureStore.set("fuyu.resume.v1", JSON.stringify([{ at: 1000, ms: 220, link: "lan", hiddenMs: 5000, reused: true }]));
  secureStore.set("fuyu.paired.v2", JSON.stringify([]));

  const phone = new Connection();
  await phone.load();
  await resumeLog.load();
  t.after(() => {
    phone.exitDemo();
    setDemoMode(false);
  });

  const biometricStore = createBiometricSettingStore({
    read: () => readJsonNowResult("fuyu.biometricApproval.v1"),
    write: async (val) => void secureStore.set("fuyu.biometricApproval.v1", JSON.stringify(val)),
    isDemo: isDemoMode,
    onDemoChange: onDemoModeChange,
  });

  let pushWrites = 0;
  let systemRequests = 0;
  let keepAliveCalls = 0;
  const pushPrefs = createPrefsStore({
    read: async () => ({ ...DEFAULT_PREFS, enabled: true, keepAlive: false }),
    write: async () => {
      pushWrites += 1;
    },
  });
  await pushPrefs.load();
  const push = createPushController({
    connection: {
      subscribe: phone.subscribe,
      computers: () => [],
      rpcFor: () => null,
      isDemo: () => phone.snapshot().demo,
    },
    system: {
      platform: "apns",
      environment: "production",
      language: () => "zh",
      permission: async () => "granted",
      request: async () => {
        systemRequests += 1;
        return "granted";
      },
      token: async () => "tok-1",
      onToken: () => () => undefined,
      presented: async () => [],
      dismiss: async () => undefined,
      dismissAll: async () => undefined,
      setBadge: async () => undefined,
      openSettings: async () => undefined,
      showLocal: async () => undefined,
    },
    prefs: pushPrefs,
    keepAlive: {
      start: () => { keepAliveCalls += 1; },
      stop: () => { keepAliveCalls += 1; },
      running: () => false,
    },
    app: { state: () => "active", subscribe: () => () => undefined },
    now: () => 10_000,
    schedule: () => () => undefined,
    localText: () => ({ title: "", body: "" }),
  });

  assert.equal(biometricStore.isEnabled(), true);
  assert.equal(language.get(), "zh");
  assert.equal(jellyLook.get(), "desktop");
  assert.equal(desktopJelly.get(), "vector");
  assert.equal(await hasCloudSpeechConsent(), false);

  const before = snapshotStore();
  const outboxDiskWrites = [];
  const outbox = new Outbox({
    sender: () => null,
    save: (entries) => {
      if (phone.snapshot().demo) return;
      outboxDiskWrites.push(entries.filter((entry) => entry.desktopId !== DEMO_DESKTOP_ID));
    },
    newId: () => "demo-msg-1",
    busy: () => true,
  });

  phone.enterDemo("zh");
  assert.equal(isDemoMode(), true);

  biometricStore.setDemoEnabled(true);
  await biometricStore.setEnabled(false);
  assert.equal(biometricStore.isDemoEnabled(), true);
  assert.equal(biometricStore.isEnabled(), true);

  await language.set("en");
  assert.equal(language.get(), "en");

  await jellyLook.set("neon");
  assert.equal(jellyLook.get(), "neon");
  await desktopJelly.set("flat");
  assert.equal(desktopJelly.get(), "flat");

  await phone.setLinkSettings({ mode: "direct", relayUrl: "", accessCode: "" });
  await phone.setLinkSettings({ mode: "selfHost", relayUrl: "wss://relay.example/ws", accessCode: "secret" });

  assert.equal(await push.enable(), "unavailable");
  await push.disable();
  await push.setKind("desk-1", "approval", false);
  assert.equal(await push.setKeepAlive(true), "unavailable");
  await push.dismissPrompt();
  assert.equal(pushWrites, 0);
  assert.equal(systemRequests, 0);
  assert.equal(keepAliveCalls, 0);

  await phone.rename("Attacker Phone");

  resumeLog.start(1000, false);
  resumeLog.finish("lan", true);
  resumeLog.clear();
  assert.deepEqual(resumeLog.snapshot(), []);

  await grantCloudSpeechConsent();
  assert.equal(await hasCloudSpeechConsent(), true);

  await outbox.submit({ desktopId: DEMO_DESKTOP_ID, provider: "claudeCode", sessionId: "demo-need" }, { text: "demo prompt" });
  assert.equal(outboxDiskWrites.length, 0);

  assert.deepEqual(snapshotStore(), before);

  phone.exitDemo();
  assert.equal(isDemoMode(), false);
  assert.equal(biometricStore.isDemoEnabled(), false);
  assert.equal(biometricStore.isEnabled(), true);
  assert.equal(language.get(), "zh");
  assert.equal(jellyLook.get(), "desktop");
  assert.equal(desktopJelly.get(), "vector");
  assert.equal(phone.snapshot().deviceName, "Real Phone");
  assert.equal(phone.snapshot().linkSettings.mode, "auto");
  assert.equal(resumeLog.snapshot().length, 1);
  assert.equal(await hasCloudSpeechConsent(), false);
  assert.deepEqual(snapshotStore(), before);
});

test("keychain read failure or corrupt value fails closed as enabled until readable again", async () => {
  assert.deepEqual(interpretBiometricSetting({ ok: true, value: null }), { enabled: false, readError: false });
  assert.deepEqual(interpretBiometricSetting({ ok: true, value: "off" }), { enabled: false, readError: false });
  assert.deepEqual(interpretBiometricSetting({ ok: true, value: "on" }), { enabled: true, readError: false });
  assert.deepEqual(interpretBiometricSetting({ ok: true, value: "corrupt" }), { enabled: true, readError: true });
  assert.deepEqual(interpretBiometricSetting({ ok: false, error: new Error("keychain locked") }), { enabled: true, readError: true });

  let readResult = { ok: false, error: new Error("keychain locked") };
  let demo = false;
  let writes = 0;
  const demoListeners = new Set();
  const store = createBiometricSettingStore({
    read: () => readResult,
    write: async (next) => {
      writes += 1;
      readResult = { ok: true, value: next };
    },
    isDemo: () => demo,
    onDemoChange: (listener) => {
      demoListeners.add(listener);
      return () => demoListeners.delete(listener);
    },
  });

  assert.equal(store.isEnabled(), true);
  assert.equal(store.hasReadError(), true);

  let authCalls = 0;
  const decided = [];
  const itemA = { key: "desk-1:a1", desktopId: "desk-1", id: "a1" };
  const decide = wrapDecideWithBiometric({
    decide: async (item, decision) => void decided.push([item.key, decision]),
    isEnabled: () => store.isEnabled(),
    isDemo: () => demo,
    isGraceValid: () => false,
    markVerified: () => undefined,
    authenticate: async () => {
      authCalls += 1;
      return false;
    },
    isStillCurrent: () => true,
  });
  await decide(itemA, "allow");
  assert.equal(authCalls, 1);
  assert.deepEqual(decided, []);

  demo = true;
  for (const listener of demoListeners) listener(true);
  store.setDemoEnabled(true);
  assert.equal(store.isDemoEnabled(), true);
  await store.setEnabled(false);
  assert.equal(writes, 0);
  assert.equal(store.isEnabled(), true);
  assert.equal(store.hasReadError(), true);

  demo = false;
  for (const listener of demoListeners) listener(false);
  assert.equal(store.isDemoEnabled(), false);
  assert.equal(store.isEnabled(), true);
  assert.equal(store.hasReadError(), true);

  readResult = { ok: true, value: "off" };
  store.refresh();
  assert.equal(store.isEnabled(), false);
  assert.equal(store.hasReadError(), false);
});

test("save failure while toggling biometric setting leaves grace and outcome unverified", async () => {
  let verified = 0;
  let invalidated = 0;
  const outcome = await toggleBiometricSetting({
    current: false,
    next: true,
    demo: false,
    availability: "ready",
    authenticate: async () => true,
    save: async () => {
      throw new Error("keychain full");
    },
    markVerified: () => { verified += 1; },
    invalidate: () => { invalidated += 1; },
  });
  assert.deepEqual(outcome, { changed: false, reason: "save-failed" });
  assert.equal(verified, 0);
  assert.equal(invalidated, 0);
});
