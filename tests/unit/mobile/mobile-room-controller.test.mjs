import assert from "node:assert/strict";
import { test } from "node:test";
import { ensureRoomController, SECRET_ROOMS } from "../../../plugins/v3/official/mobile-bridge/src/roomState.ts";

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
