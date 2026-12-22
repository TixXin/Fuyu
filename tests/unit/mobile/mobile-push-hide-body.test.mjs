import assert from "node:assert/strict";
import test from "node:test";
import "./phoneRuntime.mjs";

const { createHideBodySwitch } = await import("../../../src/mobile/src/push/pushSync.ts");

const settle = () => new Promise((resolve) => setImmediate(resolve));

function memoryPrefs() {
  let value = { hideBody: false };
  return {
    get: () => value,
    load: async () => value,
    async update(patch) {
      value = { ...value, ...patch };
    },
  };
}

for (const pause of [false, true]) {
  test(`tapping the hide content switch ${pause ? "while a save is running" : "twice at once"} never leaves it saying something else than what the system has`, async () => {
    for (const outcomes of [[true, false], [false, true], [false, false], [true, true]]) {
      let actual = false;
      let line = Promise.resolve();
      const prefs = memoryPrefs();
      const setHideBody = createHideBodySwitch({
        prefs,
        applyHideBody: () => {
          line = line.then(async () => {
            await settle();
            const ok = outcomes.shift();
            if (ok) actual = prefs.get().hideBody;
            return { ok, hidden: actual };
          });
          return line;
        },
      });
      const label = JSON.stringify(outcomes);
      const allSaved = outcomes.every(Boolean);
      const first = setHideBody(true);
      if (pause) await settle();
      const [older, newest] = await Promise.all([first, setHideBody(false)]);
      assert.equal(older, true, `${label}: a tap replaced by a later one reports nothing`);
      assert.equal(newest, prefs.get().hideBody === false, `${label}: the last tap reports whether it holds`);
      assert.equal(prefs.get().hideBody, actual, label);
      if (allSaved) assert.equal(actual, false, "the last tap wins");
    }
  });
}
