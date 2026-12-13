import assert from "node:assert/strict";
import { test } from "node:test";
import { createAttendance } from "../../../plugins/v3/official/mobile-bridge/src/attendance.ts";

function setup(answer = async () => undefined) {
  const told = [];
  let phones = 0;
  const attendance = createAttendance(
    (params) => {
      told.push(params.attending);
      return answer(params);
    },
    () => phones,
  );
  return { told, attendance, connect: (count) => { phones = count; return attendance.sync(); } };
}

test("the plugin says someone can answer only while a phone is connected", async () => {
  const { told, attendance, connect } = setup();
  await connect(0);
  await attendance.repeat();
  await attendance.stop();
  assert.deepEqual(told, []);
  await connect(1);
  await connect(2);
  assert.deepEqual(told, [true]);
  await connect(0);
  assert.deepEqual(told, [true, false]);
  await connect(1);
  await attendance.repeat();
  await attendance.stop();
  assert.deepEqual(told, [true, false, true, true, false]);
});

test("a Fuyu that cannot be told is asked again when a phone connects next time", async () => {
  const { told, connect } = setup(async () => {
    throw Object.assign(new Error("no attend here"), { code: "no-method" });
  });
  await connect(1);
  await connect(1);
  await connect(0);
  assert.deepEqual(told, [true, true]);
});
