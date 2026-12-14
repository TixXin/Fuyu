import assert from "node:assert/strict";
import { test } from "node:test";
import { ensureRoomController, SECRET_ROOMS } from "../../../plugins/v3/official/mobile-bridge/src/roomState.ts";
import { relayLine, relayNeedsAttention, TEXT } from "../../../plugins/v3/official/mobile-bridge/src/text.ts";

function device(id) {
  return { id, name: id, publicKey: "k", pairedAt: 1, lastSeenAt: 1 };
}

function rig(ids) {
  const values = new Map();
  const secrets = {
    get: async ({ name }) => ({ value: values.get(name) ?? null }),
    set: async ({ name, value }) => void values.set(name, value),
    remove: async ({ name }) => void values.delete(name),
  };
  const book = { desktopId: "desk-rooms-0001", room: "room-legacy-000001", devices: ids.map(device) };
  return { values, secrets, book };
}

const online = (id, seq) => ({ deviceId: id, verified: true, seq });

test("removing several phones in a row never drops the only room an offline phone still knows", async () => {
  const { secrets, book } = rig(["phone-away-01", "phone-b-0001", "phone-c-0001", "phone-d-0001", "phone-e-0001"]);
  const rooms = await ensureRoomController({ secrets, book, saveBook() {}, now: () => 1_000 });
  rooms.confirm(["phone-away-01", "phone-b-0001", "phone-c-0001", "phone-d-0001", "phone-e-0001"].map((id, at) => online(id, at + 1)));
  const known = rooms.active().room;

  let left = ["phone-away-01", "phone-b-0001", "phone-c-0001", "phone-d-0001", "phone-e-0001"];
  let seq = 10;
  for (const gone of ["phone-b-0001", "phone-c-0001", "phone-d-0001", "phone-e-0001"]) {
    left = left.filter((id) => id !== gone);
    await rooms.rotate(left, seq);
    seq += 10;
    rooms.confirm(left.filter((id) => id !== "phone-away-01").map((id, at) => online(id, seq - 5 + at)));
    const entry = rooms.retiring().find((item) => item.room === known);
    assert.ok(entry, `the room the offline phone knows must survive removing ${gone}`);
    assert.ok(entry.pendingDeviceIds.includes("phone-away-01"));
  }
  assert.equal(rooms.retiring().length, 1, "rooms nobody needs any more are not kept");

  rooms.confirm([online("phone-away-01", seq + 100)]);
  assert.deepEqual(rooms.retiring(), []);
});

test("a secret store that cannot be read is an error, never a reason to replace the room", async () => {
  const { values, secrets, book } = rig(["phone-away-01"]);
  const first = await ensureRoomController({ secrets, book, saveBook() {} });
  const room = first.active().room;
  const saved = values.get(SECRET_ROOMS);

  const locked = { ...secrets, get: async () => Promise.reject(new Error("keychain locked")) };
  await assert.rejects(ensureRoomController({ secrets: locked, book, saveBook() {} }), /keychain locked/);
  assert.equal(values.get(SECRET_ROOMS), saved);
  assert.equal(book.room, room);

  const again = await ensureRoomController({ secrets, book, saveBook() {} });
  assert.equal(again.active().room, room);
});

const noWait = async () => {};

test("a room that could not be saved is never handed out, so a restart still meets every phone", async () => {
  const { values, secrets, book } = rig(["phone-a-0001", "phone-b-0001"]);
  const warnings = [];
  let broken = false;
  let writes = 0;
  const flaky = {
    ...secrets,
    set: async (params) => {
      writes += 1;
      if (broken) throw new Error("keychain locked");
      return secrets.set(params);
    },
  };
  const options = { secrets: flaky, book, saveBook() {}, wait: noWait, warn: (message) => warnings.push(message) };
  const rooms = await ensureRoomController(options);
  rooms.confirm([online("phone-a-0001", 1), online("phone-b-0001", 2)]);
  const before = rooms.active().room;

  broken = true;
  writes = 0;
  await rooms.rotate(["phone-a-0001"], 5);
  assert.equal(rooms.active().room, before);
  assert.equal(book.room, before);
  assert.ok(writes > 1, "a failed write is tried again");
  assert.equal(warnings.length, 1);

  const restarted = await ensureRoomController({ ...options, secrets });
  assert.equal(restarted.active().room, before);

  broken = false;
  await rooms.rotate(["phone-a-0001"], 6);
  assert.notEqual(rooms.active().room, before);
  assert.equal(JSON.parse(values.get(SECRET_ROOMS)).active.room, rooms.active().room);
});

test("one failed write does not stop the room from changing", async () => {
  const { secrets, book } = rig(["phone-a-0001"]);
  let failures = 0;
  const flaky = {
    ...secrets,
    set: async (params) => {
      if (failures > 0) {
        failures -= 1;
        throw new Error("busy");
      }
      return secrets.set(params);
    },
  };
  const rooms = await ensureRoomController({ secrets: flaky, book, saveBook() {}, wait: noWait });
  const before = rooms.active().room;
  failures = 1;
  await rooms.rotate(["phone-a-0001"], 1);
  assert.notEqual(rooms.active().room, before);
  const restarted = await ensureRoomController({ secrets, book, saveBook() {} });
  assert.equal(restarted.active().room, rooms.active().room);
});

test("a phone that connects while the new room is being saved keeps the room it was given", async () => {
  const { secrets, book } = rig(["phone-away-01", "phone-b-0001", "phone-c-0001"]);
  let seq = 3;
  let release = null;
  let hold = false;
  const slow = {
    ...secrets,
    set: async (params) => {
      if (hold) await new Promise((resolve) => (release = resolve));
      return secrets.set(params);
    },
  };
  const rooms = await ensureRoomController({ secrets: slow, book, saveBook() {}, wait: noWait });
  rooms.confirm([online("phone-away-01", 1), online("phone-b-0001", 2), online("phone-c-0001", 3)]);
  await rooms.rotate(["phone-away-01", "phone-b-0001"], () => seq);
  rooms.confirm([online("phone-b-0001", ++seq)]);
  const given = rooms.active().room;

  hold = true;
  const rotating = rooms.rotate(["phone-away-01", "phone-b-0001"], () => seq);
  while (!release) await new Promise((resolve) => setImmediate(resolve));
  const late = ++seq;
  assert.equal(rooms.active().room, given, "phones greeted before the save still get the saved room");
  hold = false;
  release();
  await rotating;
  rooms.confirm([online("phone-away-01", late)]);
  assert.ok(rooms.retiring().some((entry) => entry.room === given && entry.pendingDeviceIds.includes("phone-away-01")));
});

test("upgrading with a secret store that cannot be written keeps the old room instead of losing the phones", async () => {
  const { secrets, book } = rig(["phone-a-0001"]);
  const legacy = book.room;
  const readOnly = { ...secrets, set: async () => Promise.reject(new Error("keychain locked")) };
  const rooms = await ensureRoomController({ secrets: readOnly, book, saveBook() {}, wait: noWait, warn() {} });
  assert.equal(rooms.active().room, legacy);
  assert.equal(book.room, legacy);

  const later = await ensureRoomController({ secrets, book, saveBook() {} });
  assert.notEqual(later.active().room, legacy);
  assert.ok(later.retiring().some((entry) => entry.room === legacy && entry.pendingDeviceIds.includes("phone-a-0001")));
});

test("settings name the clock when the relay refuses a computer whose time is off", () => {
  for (const copy of Object.values(TEXT)) {
    for (const state of ["error", "connecting", "offline"]) {
      assert.equal(relayLine(copy, { state, error: "ROOM_PROOF_CLOCK" }), copy.relayClock);
      assert.equal(relayNeedsAttention({ state, error: "ROOM_PROOF_CLOCK" }), true);
    }
    assert.equal(relayLine(copy, { state: "online", error: null }), copy.relayState.online);
    assert.equal(relayLine(copy, { state: "error", error: "ROOM_PROOF_INVALID" }), copy.relayState.error);
    assert.equal(relayNeedsAttention({ state: "connecting", error: null }), false);
  }
});
