import assert from "node:assert/strict";
import { test } from "node:test";
import { renderSlot } from "../../../packages/plugin-base/src/testing/index.mjs";
import { DEFAULT_SETTINGS, METHODS } from "../../../plugins/v3/official/countdown/src/model.ts";
import { loadWindowPart } from "./windowPart.mjs";

const NOW = new Date(2026, 11, 23, 12).getTime();
const base = { pinned: false, kind: "countdown", repeat: false, bgRev: null };

async function open(t, items = [], locale = "zh-CN") {
  const realNow = Date.now;
  Date.now = () => NOW;
  t.after(() => {
    Date.now = realNow;
  });
  const state = { items, settings: DEFAULT_SETTINGS, at: 1 };
  const calls = Object.fromEntries([METHODS.snapshot, METHODS.add, METHODS.update].map((method) => [method, state]));
  const view = await renderSlot(await loadWindowPart("countdown", "settings.tsx"), { slot: "settings.section/v1", locale, calls });
  t.after(() => view.unmount());
  const button = (label) => {
    const found = view.findAll("button").find((node) => node.textContent === label || node.getAttribute("aria-label") === label);
    assert.ok(found, `a button named ${label}`);
    return found;
  };
  return { view, button, sent: (method) => view.calls.filter((call) => call.method === method).map((call) => call.params) };
}

test("a monthly date on the 31st says what happens in shorter months", async (t) => {
  const { view, button, sent } = await open(t);
  await view.input(view.find("input[maxlength]"), "还款");
  await view.click(button("每月"));
  await view.input(view.find('input[type="date"]'), "2026-10-15");
  assert.match(view.text(), /每月 15 日重复，下次是 2027-01-15。/);
  assert.doesNotMatch(view.text(), /最后一天/, "every month has a 15th");
  await view.input(view.find('input[type="date"]'), "2026-10-31");
  assert.match(view.text(), /每月 31 日重复，下次是 2026-12-31。没有 31 日的月份，算在当月最后一天。/);
  await view.click(button("添加"));
  const [added] = sent(METHODS.add);
  assert.deepEqual([added.date, added.repeat, added.repeatRule], ["2026-10-31", false, { every: "month" }]);
});

test("a weekly date starts from today, takes several days and needs at least one", async (t) => {
  const { view, button, sent } = await open(t);
  await view.input(view.find("input[maxlength]"), "检查库存");
  await view.click(button("每周"));
  assert.equal(button("周三").getAttribute("aria-pressed"), "true");
  await view.click(button("周三"));
  assert.match(view.text(), /至少选一天/);
  assert.equal(button("添加").disabled, true);
  await view.click(button("周五"));
  await view.click(button("周一"));
  assert.match(view.text(), /下次是 2026-12-25/);
  await view.click(button("添加"));
  assert.deepEqual(sent(METHODS.add)[0].repeatRule, { every: "week", weekdays: [1, 5] });
});

test("lunar dates keep yearly repeat; monthly and weekly are off and say why", async (t) => {
  const { view, button, sent } = await open(t);
  await view.input(view.find("input[maxlength]"), "中秋");
  await view.click(button("农历"));
  assert.deepEqual([button("每月").disabled, button("每周").disabled, button("每年").disabled], [true, true, false]);
  assert.match(view.text(), /每月和每周重复只支持公历/);
  await view.click(button("每年"));
  await view.click(button("添加"));
  const [added] = sent(METHODS.add);
  assert.deepEqual([added.calendar, added.repeat, added.repeatRule], ["lunar", true, null]);
});

test("the list names the repeat, and editing opens with it chosen", async (t) => {
  const items = [
    { ...base, id: "a", title: "Rent", date: "2026-01-31", repeatRule: { every: "month" } },
    { ...base, id: "b", title: "Stock", date: "2026-01-02", repeatRule: { every: "week", weekdays: [1, 5] } },
    { ...base, id: "c", title: "Birthday", date: "1990-05-04", repeat: true },
  ];
  const { view, button, sent } = await open(t, items, "en");
  assert.match(view.text(), /2026-12-31 · Monthly on the 31st · 8 days left/);
  assert.match(view.text(), /2026-12-25 · Weekly on Mon, Fri · 2 days left/);
  assert.match(view.text(), /1990-05-04 · Yearly · /);
  await view.click(view.findAll('button[aria-label="Edit"]')[1]);
  const form = view.find(".is-edit");
  assert.equal(form.querySelector('[role="radio"][aria-checked="true"].is-on:not([disabled])') !== null, true);
  assert.deepEqual([...form.querySelectorAll('[aria-pressed="true"]')].map((node) => node.getAttribute("aria-label")), ["Monday", "Friday"]);
  await view.click(button("Save"));
  assert.deepEqual(sent(METHODS.update)[0].repeatRule, { every: "week", weekdays: [1, 5] });
});
