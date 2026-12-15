import assert from "node:assert/strict";
import test from "node:test";
import { lineActivity, needsAnswer, noticeActivity, normalizeActivities, percentText, pressKey } from "../../../src/desktop/ui/features/plugin-kernel/activities/activityModel.ts";
import { ACTIVITY_LINE, ACTIVITY_NOTICE, activityContributions } from "../../../src/desktop/ui/features/plugin-kernel/plugin/activityContributions.ts";

const raw = (id, extra = {}) => ({ id, source: "ci", sender: "local-api/ci", name: "CI", title: `Job ${id}`, body: null, progress: null, state: "running", icon: null, buttons: [], updatedAt: 1, ...extra });

test("normalizeActivities drops entries the island cannot show and sorts newest first", () => {
  const list = normalizeActivities({
    activities: [
      raw("old", { updatedAt: 1 }),
      raw("new", { updatedAt: 5, progress: 2, state: "paused", buttons: [{ id: "ok", label: "OK" }, { id: "", label: "x" }, "y"] }),
      { id: "no-title", source: "ci", sender: "local-api/ci" },
      null,
    ],
  });
  assert.deepEqual(list.map((item) => item.id), ["new", "old"]);
  assert.equal(list[0].progress, null);
  assert.equal(list[0].state, "running");
  assert.deepEqual(list[0].buttons, [{ id: "ok", label: "OK" }]);
  assert.deepEqual(normalizeActivities(null), []);
  assert.deepEqual(normalizeActivities({ activities: "x" }), []);
});

test("the collapsed line shows what needs you before what is just running", () => {
  const running = normalizeActivities({ activities: [raw("a", { updatedAt: 3 })] })[0];
  const waiting = normalizeActivities({ activities: [raw("b", { state: "waiting", updatedAt: 1 })] })[0];
  const done = normalizeActivities({ activities: [raw("c", { state: "success", updatedAt: 9 })] })[0];
  assert.equal(lineActivity([done, running, waiting]).id, "b");
  assert.equal(lineActivity([done, running]).id, "a");
  assert.equal(lineActivity([done]).id, "c");
  assert.equal(lineActivity([]), null);
});

test("only unfinished activities with buttons or waiting ask for an answer", () => {
  const [withButtons, plain, finished] = normalizeActivities({
    activities: [
      raw("buttons", { updatedAt: 3, buttons: [{ id: "stop", label: "Stop" }] }),
      raw("plain", { updatedAt: 2 }),
      raw("finished", { updatedAt: 1, state: "failed", buttons: [{ id: "retry", label: "Retry" }] }),
    ],
  });
  assert.equal(needsAnswer(withButtons), true);
  assert.equal(needsAnswer(plain), false);
  assert.equal(needsAnswer(finished), false);
  assert.equal(noticeActivity([finished, plain, withButtons]).id, "buttons");
  assert.equal(noticeActivity([finished, plain]), null);
});

test("percentText rounds and leaves unknown progress empty", () => {
  assert.equal(percentText(0.426), "43%");
  assert.equal(percentText(1), "100%");
  assert.equal(percentText(null), null);
});

test("pressKey keeps apart a plugin's activity and a script's with the same id", () => {
  const [script, plugin] = normalizeActivities({
    activities: [
      { id: "build", source: "ci", sender: "local-api/ci", title: "CI", updatedAt: 5 },
      { id: "build", source: "github", sender: "github", title: "Run", updatedAt: 5 },
    ],
  });
  assert.notEqual(pressKey(script), pressKey(plugin));
  assert.notEqual(pressKey(script), pressKey({ ...script, updatedAt: 6 }));
});

test("activityContributions emits line, notice and reveal for a waiting plugin activity", () => {
  const list = normalizeActivities({
    activities: [raw("deploy", { sender: "@acme/ci", source: "ci", state: "waiting", progress: 0.5, buttons: [{ id: "ok", label: "OK" }], updatedAt: 5 })],
  });
  const t = {
    activities: {
      states: { running: "running", waiting: "waiting", success: "done", failed: "failed" },
      more: (count) => `+${count}`,
      label: (name, title, status) => `${name}: ${title} (${status})`,
    },
  };
  const out = activityContributions(list, t);
  assert.equal(out.some((item) => item.kind === "line" && item.item === ACTIVITY_LINE), true);
  assert.equal(out.some((item) => item.kind === "notice" && item.item === ACTIVITY_NOTICE), true);
  assert.equal(out.some((item) => item.kind === "reveal"), true);
});
