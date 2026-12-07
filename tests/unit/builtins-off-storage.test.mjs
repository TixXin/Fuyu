import assert from "node:assert/strict";
import test from "node:test";
import {
  BUILTINS_OFF_TIMERS_KEY,
  BUILTINS_OFF_TIMERS_MIGRATED_KEY,
  prepareBuiltinsOffStorage,
  restoreBuiltinsOffStorage,
  withBuiltinsOffPassStorage,
} from "../regression/builtinsOffStorage.ts";

function fakeStorage(initial = {}) {
  const map = new Map(Object.entries(initial));
  return {
    keys: () => [...map.keys()],
    getItem: (key) => (map.has(key) ? map.get(key) : null),
    setItem: (key, value) => {
      map.set(key, String(value));
    },
    removeItem: (key) => {
      map.delete(key);
    },
  };
}

test("builtins-off does not seed a live ticking timer during unrelated feature passes such as local-api", async () => {
  const storage = fakeStorage({ "fuyu-existing": "kept", "other-key": "untouched" });
  const original = prepareBuiltinsOffStorage(storage, storage.keys(), "fuyu-locale", 1_000);
  assert.equal(storage.getItem(BUILTINS_OFF_TIMERS_KEY), null);

  let duringLocalApi = "unset";
  await withBuiltinsOffPassStorage(
    storage,
    "feature",
    "local-api",
    async () => {
      duringLocalApi = storage.getItem(BUILTINS_OFF_TIMERS_KEY);
    },
    2_000,
  );
  assert.equal(duringLocalApi, null);

  let duringBaseline = null;
  await withBuiltinsOffPassStorage(
    storage,
    "baseline",
    undefined,
    async () => {
      duringBaseline = JSON.parse(storage.getItem(BUILTINS_OFF_TIMERS_KEY) ?? "null");
      storage.setItem(BUILTINS_OFF_TIMERS_MIGRATED_KEY, JSON.stringify({ at: 3_000 }));
    },
    3_000,
  );
  assert.deepEqual(duringBaseline, [
    { id: "lab-countdown", kind: "countdown", durationMs: 3_600_000, elapsedMs: 0, runningSince: 3_000, alerted: false },
  ]);
  assert.equal(storage.getItem(BUILTINS_OFF_TIMERS_KEY), null);
  assert.equal(storage.getItem(BUILTINS_OFF_TIMERS_MIGRATED_KEY), null);

  let duringFake = "unset";
  await withBuiltinsOffPassStorage(
    storage,
    "feature",
    "lab.leaky",
    async () => {
      duringFake = storage.getItem(BUILTINS_OFF_TIMERS_KEY);
    },
    3_500,
  );
  assert.equal(duringFake, null);

  let duringTimer = null;
  await withBuiltinsOffPassStorage(
    storage,
    "feature",
    "timer",
    async () => {
      duringTimer = JSON.parse(storage.getItem(BUILTINS_OFF_TIMERS_KEY) ?? "null");
    },
    4_000,
  );
  assert.deepEqual(duringTimer, [
    { id: "lab-countdown", kind: "countdown", durationMs: 3_600_000, elapsedMs: 0, runningSince: 4_000, alerted: false },
  ]);
  assert.equal(storage.getItem(BUILTINS_OFF_TIMERS_KEY), null);

  restoreBuiltinsOffStorage(storage, storage.keys(), original);
  assert.equal(storage.getItem("fuyu-existing"), "kept");
  assert.equal(storage.getItem("fuyu-save-directory"), null);
  assert.equal(storage.getItem("other-key"), "untouched");
});
