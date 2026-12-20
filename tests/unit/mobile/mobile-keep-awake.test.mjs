import assert from "node:assert/strict";
import { test } from "node:test";
import {
  broadcastIpv4,
  decodePairing,
  decodeWakeTargets,
  encodePairing,
  encodeWakeTargets,
  isWakeBroadcast,
  MAX_WAKE_TARGETS,
  mergeWakeTargets,
  normalizeMac,
  normalizeWakeTarget,
  readWakeTargets,
} from "../../../packages/mobile-client/src/index.mjs";
import { wakeTargets } from "../../../packages/mobile-client/src/node/endpoints.mjs";
import { createHandlers, forwardEvents, TranscriptFanout } from "../../../plugins/v3/official/mobile-bridge/src/handlers.ts";
import { forwardKeepAwake, parseKeepAwakeStatus, readKeepAwakeStatus } from "../../../plugins/v3/official/mobile-bridge/src/keepAwakeBridge.ts";
import { createHandlers as createFakeHandlers, createState } from "../../../scripts/mobile/fake-desktop/handlers.mjs";
import { fakeWakeTargets, runAwakeCommand } from "../../../scripts/mobile/fake-desktop/awake.mjs";
import { readSystem } from "../../../src/mobile/src/core/computerData.ts";
import { hasWakeTargets, readKeepAwakeEvent, resolveDesktopKeepAwake } from "../../../src/mobile/src/core/keepAwakeState.ts";
import { en } from "../../../src/mobile/src/i18n/en.ts";
import { zh } from "../../../src/mobile/src/i18n/zh.ts";
import { loadPhone } from "./phoneRuntime.mjs";

await loadPhone();
const { parsePairedList } = await import("../../../src/mobile/src/core/pairStore.ts");

test("wake target validation rejects malformed, zero, broadcast MACs and public or invalid IPs", () => {
  assert.equal(normalizeMac("aa-bb-cc-dd-ee-ff"), "AA:BB:CC:DD:EE:FF");
  assert.equal(normalizeMac(" 01:23:45:67:89:ab "), "01:23:45:67:89:AB");
  assert.equal(normalizeMac("00:00:00:00:00:00"), null);
  assert.equal(normalizeMac("ff:ff:ff:ff:ff:ff"), null);
  assert.equal(normalizeMac("aa:bb-cc:dd:ee:ff"), null);
  assert.equal(normalizeMac("not-a-mac"), null);

  assert.equal(isWakeBroadcast("192.168.1.255"), true);
  assert.equal(isWakeBroadcast("10.0.255.255"), true);
  assert.equal(isWakeBroadcast("172.16.255.255"), true);
  assert.equal(isWakeBroadcast("255.255.255.255"), true);
  assert.equal(isWakeBroadcast("8.8.8.255"), false);
  assert.equal(isWakeBroadcast("127.0.0.255"), false);
  assert.equal(isWakeBroadcast("100.64.0.255"), false);

  assert.equal(broadcastIpv4("192.168.1.42", "255.255.255.0"), "192.168.1.255");
  assert.equal(broadcastIpv4("10.12.3.4", "255.255.0.0"), "10.12.255.255");
  assert.equal(broadcastIpv4("192.168.1.42", "255.0.255.0"), null);
  assert.equal(broadcastIpv4("8.8.8.8", "255.255.255.0"), null);

  assert.equal(normalizeWakeTarget({ mac: "aa:bb:cc:dd:ee:01", broadcast: "8.8.8.255" }), null);
  assert.deepEqual(normalizeWakeTarget({ m: "aa-bb-cc-dd-ee-01", b: "192.168.1.255" }), {
    mac: "AA:BB:CC:DD:EE:01",
    broadcast: "192.168.1.255",
  });

  const many = Array.from({ length: MAX_WAKE_TARGETS + 3 }, (_, index) => ({
    mac: `aa:bb:cc:dd:ee:0${index + 1}`,
    broadcast: "192.168.1.255",
  }));
  const cleaned = readWakeTargets([
    ...many,
    { mac: "AA:BB:CC:DD:EE:01", broadcast: "192.168.1.255" },
    { mac: "00:00:00:00:00:00", broadcast: "192.168.1.255" },
    { mac: "aa:bb:cc:dd:ee:99", broadcast: "1.2.3.255" },
  ]);
  assert.equal(cleaned.length, MAX_WAKE_TARGETS);
  assert.deepEqual(decodeWakeTargets(encodeWakeTargets(cleaned)), cleaned);
});

test("wakeTargets extracts only non-virtual LAN interfaces with directed broadcast", () => {
  const result = wakeTargets({
    lo0: [{ family: "IPv4", internal: true, address: "127.0.0.1", netmask: "255.0.0.0", mac: "00:00:00:00:00:00" }],
    utun3: [{ family: "IPv4", internal: false, address: "100.64.0.5", netmask: "255.192.0.0", mac: "aa:bb:cc:dd:ee:01" }],
    docker0: [{ family: "IPv4", internal: false, address: "172.17.0.1", netmask: "255.255.0.0", mac: "aa:bb:cc:dd:ee:02" }],
    en0: [
      { family: "IPv6", internal: false, address: "fe80::1", netmask: "ffff::", mac: "aa:bb:cc:dd:ee:10" },
      { family: "IPv4", internal: false, address: "192.168.1.24", netmask: "255.255.255.0", mac: "aa:bb:cc:dd:ee:10" },
    ],
    en5: [{ family: "IPv4", internal: false, address: "10.0.0.8", netmask: "255.255.255.0", mac: "11-22-33-44-55-66" }],
  });
  assert.deepEqual(result, [
    { mac: "AA:BB:CC:DD:EE:10", broadcast: "192.168.1.255" },
    { mac: "11:22:33:44:55:66", broadcast: "10.0.0.255" },
  ]);
});

test("pairing payload and pairStore preserve optional wake targets and stay compatible with legacy entries", () => {
  const base = {
    desktop: { id: "desktop-0001", publicKey: "pk-1", name: "Studio" },
    endpoints: { lan: ["ws://192.168.1.24:47899/ws"] },
    token: "tok-1",
    expiresAt: Date.now() + 60_000,
  };
  const legacyDecoded = decodePairing(encodePairing(base));
  assert.equal("wake" in legacyDecoded, false);

  const withWake = decodePairing(encodePairing({
    ...base,
    wake: [
      { mac: "aa:bb:cc:dd:ee:10", broadcast: "192.168.1.255" },
      { mac: "00:00:00:00:00:00", broadcast: "192.168.1.255" },
    ],
  }));
  assert.deepEqual(withWake.wake, [{ mac: "AA:BB:CC:DD:EE:10", broadcast: "192.168.1.255" }]);

  const parsed = parsePairedList([
    {
      desktop: { id: "d-1", name: "Studio", publicKey: "pk-1" },
      endpoints: { lan: ["ws://192.168.1.24:47899/ws"] },
      pairedAt: 1,
      onboarded: true,
      wake: [
        { mac: "aa-bb-cc-dd-ee-10", broadcast: "192.168.1.255" },
        { mac: "aa:bb:cc:dd:ee:11", broadcast: "8.8.8.255" },
      ],
    },
    {
      desktop: { id: "d-2", name: "Old", publicKey: "pk-2" },
      endpoints: { lan: ["192.168.1.25:47899"] },
      pairedAt: 2,
      onboarded: true,
      wake: [{ mac: "00:00:00:00:00:00", broadcast: "192.168.1.255" }],
    },
  ], null);
  assert.deepEqual(parsed[0].wake, [{ mac: "AA:BB:CC:DD:EE:10", broadcast: "192.168.1.255" }]);
  assert.equal("wake" in parsed[1], false);
  assert.equal(hasWakeTargets(parsed[0]), true);
  assert.equal(hasWakeTargets(parsed[1]), false);

  assert.deepEqual(
    mergeWakeTargets(parsed[0].wake, { wake: [{ mac: "11:22:33:44:55:66", broadcast: "10.0.0.255" }] }),
    [{ mac: "11:22:33:44:55:66", broadcast: "10.0.0.255" }],
  );
  assert.deepEqual(mergeWakeTargets(parsed[0].wake, {}), parsed[0].wake);
  assert.equal(mergeWakeTargets(undefined, {}), undefined);
});

test("mobile-bridge reports keepAwakeActive in desktop.about and forwards desktop.keepAwake changes", async () => {
  let listener = null;
  let current = { active: true, agentActive: true, manualActive: false };
  const emitted = [];
  const gateway = { emit: async (name, data) => { emitted.push({ name, data }); } };
  const services = {
    agents: { sessions: async () => ({ sessions: [], others: [] }), on: () => () => undefined },
    transcript: { tail: async () => ({ messages: [], nextCursor: null, hasMore: false }), toolOutput: async () => ({}), subscribe: async () => undefined, unsubscribe: async () => undefined, on: () => () => undefined },
    control: { capabilities: async () => ({}), sendPrompt: async () => ({ accepted: true }), interrupt: async () => ({ stopped: true }) },
    approvals: { list: async () => ({ approvals: [], at: 0 }), decide: async () => ({ accepted: true }), permission: async () => ({ decideGrant: "deny-only" }), attend: async () => ({}), on: () => () => undefined },
    todos: { list: async () => ({ todos: [] }), add: async () => ({}), update: async () => ({}), remove: async () => ({}), on: () => () => undefined },
    system: {
      setKeepAwake: async () => ({}),
      keepAwakeStatus: async () => current,
      on: (_event, fn) => {
        listener = fn;
        return () => { listener = null; };
      },
    },
    appearance: { get: async () => ({ jellyfishStyle: "vector" }), on: () => () => undefined },
  };
  const cfg = () => ({
    enabled: true,
    desktopName: "Studio",
    port: 47899,
    lan: true,
    discoverable: false,
    relayMode: "off",
    relayUrl: "",
    pushMode: "off",
    pushGatewayUrl: "",
    allowDesktopControl: false,
    keepAwake: false,
  });

  const fanout = new TranscriptFanout(services);
  const handlers = createHandlers(services, fanout, cfg, () => "Studio");
  const about = await handlers["desktop.about"]({}, {});
  assert.equal(about.keepAwakeActive, true);
  assert.equal(about.keepAwake, false);

  const stop = forwardKeepAwake(services.system, gateway);
  assert.equal(typeof listener, "function");
  listener({ kind: "volume" });
  await new Promise((resolve) => setTimeout(resolve, 10));
  assert.equal(emitted.length, 0);

  listener({ kind: "keepAwake" });
  await new Promise((resolve) => setTimeout(resolve, 10));
  assert.deepEqual(emitted, [{ name: "desktop.keepAwake", data: { active: true, agentActive: true, manualActive: false } }]);

  listener({ kind: "keepAwake" });
  await new Promise((resolve) => setTimeout(resolve, 10));
  assert.equal(emitted.length, 1);

  current = { active: false, agentActive: false, manualActive: false };
  listener({ kind: "keepAwake" });
  await new Promise((resolve) => setTimeout(resolve, 10));
  assert.equal(emitted.length, 2);
  assert.deepEqual(emitted[1], { name: "desktop.keepAwake", data: { active: false, agentActive: false, manualActive: false } });
  stop();

  const stopAll = forwardEvents(services, gateway, fanout);
  assert.ok(Array.isArray(stopAll) && stopAll.length > 0);
  for (const fn of stopAll) fn();

  assert.equal(parseKeepAwakeStatus(null), null);
  assert.equal(await readKeepAwakeStatus({ setKeepAwake: async () => ({}) }), null);
  const legacyServices = { ...services, system: { setKeepAwake: async () => ({}) } };
  const legacyAbout = await createHandlers(legacyServices, fanout, cfg, () => "Studio")["desktop.about"]({}, {});
  assert.equal("keepAwakeActive" in legacyAbout, false);
});

test("resolveDesktopKeepAwake and readSystem handle new, live, and legacy desktops", () => {
  assert.deepEqual(readKeepAwakeEvent({ active: true, agentActive: true }), { active: true, agentActive: true });
  assert.equal(readKeepAwakeEvent({ active: "yes" }), null);

  assert.deepEqual(
    resolveDesktopKeepAwake({
      about: { keepAwake: false, keepAwakeActive: false },
      live: { active: true, agentActive: true },
    }),
    { active: true, source: "live" },
  );
  assert.deepEqual(
    resolveDesktopKeepAwake({ about: { keepAwake: false, keepAwakeActive: true } }),
    { active: true, source: "about" },
  );
  assert.deepEqual(
    resolveDesktopKeepAwake({ about: { keepAwake: true, keepAwakeActive: false } }),
    { active: false, source: "about" },
  );
  assert.deepEqual(
    resolveDesktopKeepAwake({
      about: { keepAwake: false },
      system: readSystem({ keepAwake: { active: true, manualActive: false } }),
    }),
    { active: true, source: "system" },
  );
  assert.deepEqual(
    resolveDesktopKeepAwake({ about: { keepAwake: true } }),
    { active: true, source: "legacy" },
  );
  assert.deepEqual(
    resolveDesktopKeepAwake({ about: { keepAwake: false } }),
    { active: false, source: "none" },
  );
});

test("fake-desktop exposes keepAwakeActive and wake targets in normal scenario and omits them in old scenario", async () => {
  const pushed = [];
  const noopEvents = {
    appended: () => undefined,
    closed: () => undefined,
    todos: () => undefined,
    keepAwake: (payload) => pushed.push(payload),
  };
  const normalState = createState("normal", "Fake Mac");
  const normalHandlers = createFakeHandlers(normalState, noopEvents);
  const normalAbout = await normalHandlers["desktop.about"]({}, {});
  assert.equal(normalAbout.keepAwakeActive, true);
  assert.ok(fakeWakeTargets(normalState).length > 0);

  runAwakeCommand(normalState, noopEvents, "off");
  const offAbout = await normalHandlers["desktop.about"]({}, {});
  assert.equal(offAbout.keepAwakeActive, false);
  assert.deepEqual(pushed, [{ active: false, agentActive: false, manualActive: false }]);

  const oldState = createState("old", "Old Mac");
  const oldHandlers = createFakeHandlers(oldState, noopEvents);
  const oldAbout = await oldHandlers["desktop.about"]({}, {});
  assert.equal("keepAwakeActive" in oldAbout, false);
  assert.equal(fakeWakeTargets(oldState).length, 0);
});

test("mobile i18n includes offline sleep hint and keep-awake badge copy in both zh and en", () => {
  for (const key of [
    "pcOfflineSleepBanner",
    "pcOfflineSleepBody",
    "pcKeepAwakeBadge",
    "pcKeepAwakeBadgeA11y",
    "pcKeepAwakeDialogTitle",
    "pcKeepAwakeDialogBody",
    "pcKeepAwakeDialogOk",
  ]) {
    assert.equal(typeof zh[key], "string");
    assert.ok(zh[key].length > 0);
    assert.equal(typeof en[key], "string");
    assert.ok(en[key].length > 0);
  }
});
