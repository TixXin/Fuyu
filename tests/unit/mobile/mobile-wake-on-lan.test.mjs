import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import "./phoneRuntime.mjs";
import {
  buildMagicPacket,
  MAGIC_PACKET_BYTES,
  planWakePackets,
  WAKE_PORT,
} from "../../../packages/mobile-client/src/wake.mjs";

const {
  createWakePoller,
  IOS_WAKE_ON_LAN_MULTICAST_ENTITLED,
  resolveWakeAvailability,
  sendWakeForDesktop,
} = await import("../../../src/mobile/src/core/wakeOnLan.ts");

const root = fileURLToPath(new URL("../../..", import.meta.url));

test("buildMagicPacket constructs standard 102-byte Wake-on-LAN payload and rejects unsafe MACs", () => {
  const packet = buildMagicPacket("aa-bb-cc-dd-ee-ff");
  assert.ok(packet instanceof Uint8Array);
  assert.equal(packet.length, MAGIC_PACKET_BYTES);
  assert.deepEqual([...packet.slice(0, 6)], [0xff, 0xff, 0xff, 0xff, 0xff, 0xff]);
  for (let i = 0; i < 16; i += 1) {
    assert.deepEqual([...packet.slice(6 + i * 6, 12 + i * 6)], [0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff]);
  }
  assert.equal(buildMagicPacket("00:00:00:00:00:00"), null);
  assert.equal(buildMagicPacket("FF:FF:FF:FF:FF:FF"), null);
  assert.equal(buildMagicPacket("not-a-mac"), null);
  assert.equal(buildMagicPacket(null), null);
});

test("planWakePackets appends limited broadcast fallback, deduplicates, and rejects public IPs", () => {
  const plan = planWakePackets([
    { mac: "11:22:33:44:55:66", broadcast: "192.168.1.255" },
    { mac: "11-22-33-44-55-66", broadcast: "192.168.1.255" },
    { mac: "AA:BB:CC:DD:EE:FF", broadcast: "8.8.8.8" },
    { mac: "AA:BB:CC:DD:EE:FF", broadcast: "255.255.255.255" },
  ]);
  assert.deepEqual(plan, [
    { mac: "11:22:33:44:55:66", broadcast: "192.168.1.255", port: WAKE_PORT },
    { mac: "11:22:33:44:55:66", broadcast: "255.255.255.255", port: WAKE_PORT },
    { mac: "AA:BB:CC:DD:EE:FF", broadcast: "255.255.255.255", port: WAKE_PORT },
  ]);
});

test("resolveWakeAvailability gates by offline state, targets, network type and native support", () => {
  const paired = {
    desktop: { id: "d1", publicKey: "pk", name: "Mac" },
    endpoints: { lan: [], tailscale: [], relay: null },
    pairedAt: 1,
    wake: [{ mac: "11:22:33:44:55:66", broadcast: "192.168.1.255" }],
  };
  assert.deepEqual(resolveWakeAvailability({ paired, network: "wifi", online: true, connecting: false, nativeAvailable: true, demo: false }), { mode: "hidden" });
  assert.deepEqual(resolveWakeAvailability({ paired, network: "wifi", online: false, connecting: true, nativeAvailable: true, demo: false }), { mode: "hidden" });
  assert.deepEqual(resolveWakeAvailability({ paired, network: "wifi", online: false, connecting: false, nativeAvailable: true, demo: true }), { mode: "hidden" });
  assert.deepEqual(resolveWakeAvailability({ paired: { ...paired, wake: [] }, network: "wifi", online: false, connecting: false, nativeAvailable: true, demo: false }), { mode: "hidden" });
  assert.deepEqual(resolveWakeAvailability({ paired, network: "cellular", online: false, connecting: false, nativeAvailable: true, demo: false, platformOs: "android" }), { mode: "cellular" });
  assert.deepEqual(resolveWakeAvailability({ paired, network: "wifi", online: false, connecting: false, nativeAvailable: false, demo: false, platformOs: "android" }), { mode: "needs-rebuild" });
  assert.deepEqual(resolveWakeAvailability({ paired, network: "wifi", online: false, connecting: false, nativeAvailable: true, demo: false, platformOs: "android" }), { mode: "ready" });
  assert.equal(IOS_WAKE_ON_LAN_MULTICAST_ENTITLED, false);
  assert.deepEqual(resolveWakeAvailability({ paired, network: "wifi", online: false, connecting: false, nativeAvailable: true, demo: false, platformOs: "ios" }), { mode: "hidden" });
  assert.deepEqual(resolveWakeAvailability({ paired, network: "wifi", online: false, connecting: false, nativeAvailable: true, demo: false, platformOs: "ios", iosMulticastEntitled: true }), { mode: "ready" });
  const appConfig = readFileSync(`${root}src/mobile/app.config.ts`, "utf8");
  assert.equal(appConfig.includes("com.apple.developer.networking.multicast"), false);
});

test("sendWakeForDesktop sends planned packets and createWakePoller stops cleanly without leaking timers", async () => {
  const received = [];
  const paired = {
    desktop: { id: "d1", publicKey: "pk", name: "Mac" },
    endpoints: { lan: [], tailscale: [], relay: null },
    pairedAt: 1,
    wake: [{ mac: "11:22:33:44:55:66", broadcast: "10.0.0.255" }],
  };
  const outcome = await sendWakeForDesktop(paired, async (targets) => {
    received.push(...targets);
    return { sent: targets.length, failed: 0 };
  });
  assert.equal(outcome.ok, true);
  assert.equal(received.length, 2);
  assert.equal(received[0].broadcast, "10.0.0.255");
  assert.equal(received[1].broadcast, "255.255.255.255");

  const scheduled = [];
  let reconnects = 0;
  let timedOut = 0;
  const poller = createWakePoller({
    reconnect: () => { reconnects += 1; },
    onTimeout: () => { timedOut += 1; },
    delaysMs: [100, 200],
    schedule: (run, ms) => {
      const entry = { run, ms, cancelled: false };
      scheduled.push(entry);
      return () => { entry.cancelled = true; };
    },
  });
  poller.start();
  assert.equal(reconnects, 1);
  assert.equal(scheduled.length, 1);
  scheduled[0].run();
  assert.equal(reconnects, 2);
  assert.equal(scheduled.length, 2);
  poller.stop();
  assert.equal(scheduled[1].cancelled, true);
  assert.equal(timedOut, 0);

  poller.start();
  scheduled.at(-1).run();
  scheduled.at(-1).run();
  assert.equal(timedOut, 1);
  assert.equal(poller.isRunning(), false);
});
