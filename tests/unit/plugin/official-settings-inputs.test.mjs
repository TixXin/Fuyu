import assert from "node:assert/strict";
import { test } from "node:test";
import { renderSlot } from "../../../packages/plugin-base/src/testing/index.mjs";
import { DEFAULT_SETTINGS as OFF_WORK, METHODS as OFF_WORK_METHODS, normalizeSettings } from "../../../plugins/v3/official/off-work-countdown/src/model.ts";
import { EMPTY_STATE, METHODS as DIGEST_METHODS } from "../../../plugins/v3/official/todo-digest/src/model.ts";
import { loadWindowPart } from "./windowPart.mjs";

const slot = "settings.section/v1";

function offWorkHost() {
  let settings = { ...OFF_WORK };
  const snapshot = () => ({ settings, holidays: {}, holidaySync: { status: "idle", years: [], source: null, updatedAt: null, error: null }, at: Date.now() });
  return {
    [OFF_WORK_METHODS.snapshot]: snapshot,
    [OFF_WORK_METHODS.setSettings]: (patch) => {
      settings = normalizeSettings(patch, settings);
      return snapshot();
    },
  };
}

const sent = (view, method) => view.calls.filter((call) => call.method === method).map((call) => call.params);

test("off-work: a half-typed end time stays in the field until it is finished", async (t) => {
  const view = await renderSlot(await loadWindowPart("off-work-countdown", "settings.tsx"), { slot, calls: offWorkHost() });
  t.after(() => view.unmount());
  const end = view.find("#ow-end");
  await view.input(end, "01:00");
  assert.equal(end.value, "01:00");
  await view.input(end, "19:00");
  assert.equal(end.value, "19:00");
  assert.deepEqual(sent(view, OFF_WORK_METHODS.setSettings).at(-1), { workEnd: "19:00" });
  await view.input(end, "02:00");
  end.dispatchEvent(new view.window.FocusEvent("focusout", { bubbles: true }));
  await view.idle();
  assert.equal(end.value, "19:00", "leaving the field shows the time that is really in use");
});

test("off-work: clearing the payday to type another day does not save day 1", async (t) => {
  const view = await renderSlot(await loadWindowPart("off-work-countdown", "settings.tsx"), { slot, calls: offWorkHost() });
  t.after(() => view.unmount());
  const payday = view.find("#ow-payday");
  await view.input(payday, "");
  assert.equal(payday.value, "");
  assert.deepEqual(sent(view, OFF_WORK_METHODS.setSettings), []);
  await view.input(payday, "25");
  assert.deepEqual(sent(view, OFF_WORK_METHODS.setSettings), [{ paydayDay: 25 }]);
});

test("to-do digest: the daily time keeps what is typed while the host is still saving", async (t) => {
  const state = { ...EMPTY_STATE, settings: { ...EMPTY_STATE.settings, autoWrite: true }, at: 1 };
  const view = await renderSlot(await loadWindowPart("todo-digest", "settings.tsx"), {
    slot,
    calls: { [DIGEST_METHODS.state]: state, [DIGEST_METHODS.setSettings]: () => new Promise(() => {}) },
  });
  t.after(() => view.unmount());
  const time = view.find('input[type="time"]');
  await view.input(time, "02:00");
  assert.equal(time.value, "02:00");
  await view.input(time, "21:00");
  assert.equal(time.value, "21:00");
  assert.deepEqual(sent(view, DIGEST_METHODS.setSettings).at(-1), { autoTime: "21:00" });
});
