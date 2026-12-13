import assert from "node:assert/strict";
import test from "node:test";
import { MobileClient, RaceError } from "../../../packages/mobile-client/src/index.mjs";
import { pickRelayError, relayErrorKey, relayErrorNotice } from "../../../src/mobile/src/core/selfHost.ts";
import { en } from "../../../src/mobile/src/i18n/en.ts";
import { zh } from "../../../src/mobile/src/i18n/zh.ts";
import "./phoneRuntime.mjs";

const { errorCode } = await import("../../../src/mobile/src/core/link.ts");

test("official relay error codes split full, rate-limited, too-many-devices and idle with bilingual copy", () => {
  const cases = [
    ["RELAY_BUSY", "relayErrBusyTitle", "relayErrBusy"],
    ["ROOM_CAPACITY", "relayErrBusyTitle", "relayErrBusy"],
    ["RATE_LIMITED", "relayErrLimitTitle", "relayErrLimit"],
    ["IP_LIMIT", "relayErrLimitTitle", "relayErrLimit"],
    ["DEVICE_LIMIT", "relayErrDevicesTitle", "relayErrDevices"],
    ["ROOM_FULL", "relayErrDevicesTitle", "relayErrDevices"],
    ["ROOM_IDLE", "relayErrIdleTitle", "relayErrIdle"],
  ];
  for (const [code, titleKey, bodyKey] of cases) {
    assert.equal(relayErrorKey(code), bodyKey, code);
    const notice = relayErrorNotice(code);
    assert.deepEqual(notice, { titleKey, bodyKey }, code);
    assert.ok(zh[titleKey] && zh[bodyKey], `zh missing ${code}`);
    assert.ok(en[titleKey] && en[bodyKey], `en missing ${code}`);
  }
  assert.equal(relayErrorNotice("AUTH_FAILED"), null);
  assert.equal(relayErrorNotice(null), null);
});

test("errorCode surfaces official relay refusals wrapped inside RaceError", () => {
  const busy = new RaceError([
    { kind: "lan", url: "ws://192.168.1.5:47899/ws", reason: "socket error" },
    { kind: "relay", url: "wss://relay.official.test/ws", reason: "RELAY_BUSY" },
  ]);
  assert.equal(errorCode(busy), "RELAY_BUSY");

  const devices = new RaceError([
    { kind: "lan", url: "ws://192.168.1.5:47899/ws", reason: "timed out" },
    { kind: "relay", url: "wss://relay.official.test/ws", reason: "ROOM_FULL" },
  ]);
  assert.equal(errorCode(devices), "ROOM_FULL");

  const limited = new RaceError([
    { kind: "relay", url: "wss://relay.official.test/ws", reason: "RATE_LIMITED" },
  ]);
  assert.equal(errorCode(limited), "RATE_LIMITED");

  const plain = new RaceError([{ kind: "lan", url: "ws://192.168.1.5:47899/ws", reason: "socket error" }]);
  assert.equal(errorCode(plain), "NO_LINK");
});

test("pickRelayError chooses active relay refusals over idle notices across offline computers", () => {
  assert.equal(
    pickRelayError([
      { state: "offline", error: "ROOM_IDLE" },
      { state: "offline", error: "DEVICE_LIMIT" },
    ]),
    "DEVICE_LIMIT",
  );
  assert.equal(
    pickRelayError([
      { state: "online", error: "RELAY_BUSY" },
      { state: "offline", error: "ROOM_IDLE" },
    ]),
    "ROOM_IDLE",
  );
  assert.equal(
    pickRelayError([
      { state: "connecting", error: "RELAY_BUSY" },
      { state: "offline", error: "NO_LINK" },
    ]),
    null,
  );
});

test("MobileClient forwards relay errors sent on an attached relay connection", () => {
  const ws = { sent: [], closed: false, onmessage: null, onclose: null, send(text) { this.sent.push(text); }, close() { this.closed = true; } };
  const client = new MobileClient({ identity: null, deviceId: "phone-1", deviceName: "Phone", desktop: { id: "desk-1" } });
  const channel = { seal: async (message, extra) => ({ type: "cipher", ...extra }), open: async () => ({ t: "noop" }) };
  client.attach({ kind: "relay", url: "wss://relay.official.test/ws", ws }, { channel, welcome: {} });
  const drops = [];
  client.onClose((error) => drops.push(error.code));
  ws.onmessage({ data: JSON.stringify({ type: "error", code: "RATE_LIMITED" }) });
  assert.equal(client.connected, false);
  assert.equal(ws.closed, true);
  assert.deepEqual(drops, ["RATE_LIMITED"]);
});
