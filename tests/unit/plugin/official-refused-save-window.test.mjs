import assert from "node:assert/strict";
import { test } from "node:test";
import { renderSlot } from "../../../packages/plugin-base/src/testing/index.mjs";
import { DEFAULT_SETTINGS as ALARM_SETTINGS } from "../../../plugins/v3/official/alarm/src/settingsModel.ts";
import { METHODS as ALARM } from "../../../plugins/v3/official/alarm/src/model.ts";
import { DEFAULT_CONFIG as APPROVAL_CONFIG, METHODS as APPROVAL } from "../../../plugins/v3/official/antigravity-approval/src/model.ts";
import { METHODS as ISSUES } from "../../../plugins/v3/official/github-issues/src/model.ts";
import { EMPTY_STATE as IMAGE_HOST_STATE, METHODS as IMAGE_HOST } from "../../../plugins/v3/official/image-host/src/model.ts";
import { DEFAULT_CONFIG as WEATHER_CONFIG } from "../../../plugins/v3/official/weather/src/config.ts";
import { METHODS as WEATHER } from "../../../plugins/v3/official/weather/src/types.ts";
import { loadWindowPart } from "./windowPart.mjs";

const REFUSED = "这次没有保存，请再试一次。";
const refuse = (code = "file-unreadable", message = REFUSED) => {
  throw Object.assign(new Error(message), { code });
};

async function open(t, plugin, part, slot, calls) {
  const view = await renderSlot(await loadWindowPart(plugin, part), { slot, calls });
  t.after(() => view.unmount());
  return view;
}

const leave = async (view, element) => {
  element.dispatchEvent(new view.window.FocusEvent("focusout", { bubbles: true }));
  await view.idle();
};

const button = (view, name) => view.findAll("button").find((item) => item.textContent.trim() === name);

for (const [part, slot] of [["island.tsx", "island.page/v1"], ["settings.tsx", "settings.section/v1"]]) {
  test(`alarm ${slot}: the editor stays open until the change was saved`, async (t) => {
    const alarm = { id: "a", time: "07:30", label: "Up", days: [1, 2], enabled: true, tone: "chime", lastFiredMinute: null };
    const state = (label) => ({ alarms: [{ ...alarm, label }], ringing: null, snoozed: null, settings: ALARM_SETTINGS, sample: false, at: 1 });
    let refused = true;
    const view = await open(t, "alarm", part, slot, {
      [ALARM.snapshot]: () => state("Up"),
      [ALARM.update]: ({ label }) => (refused ? refuse() : state(label)),
    });
    await view.click(view.find(".fuyu-alarm__row-main") ?? button(view, "编辑"));
    await view.input('.fuyu-alarm__editor input[type="text"]', "Run");
    await view.click(button(view, "保存"));
    assert.equal(view.find('.fuyu-alarm__editor input[type="text"]').value, "Run");
    assert.ok(view.text().includes(REFUSED));
    refused = false;
    await view.click(button(view, "保存"));
    assert.equal(view.find(".fuyu-alarm__editor"), null);
    assert.ok(view.text().includes("Run"));
  });
}

test("alarm: the form for a new alarm stays open until it was saved", async (t) => {
  let refused = true;
  const empty = { alarms: [], ringing: null, snoozed: null, settings: ALARM_SETTINGS, sample: false, at: 1 };
  const view = await open(t, "alarm", "island.tsx", "island.page/v1", { [ALARM.snapshot]: () => empty, [ALARM.add]: () => (refused ? refuse() : empty) });
  await view.click(".fuyu-alarm__add-toggle");
  await view.input('.fuyu-alarm__form input[type="text"]', "Run");
  await view.click(".fuyu-alarm__form .fuyu-alarm__button");
  assert.equal(view.find('.fuyu-alarm__form input[type="text"]').value, "Run");
  refused = false;
  await view.click(".fuyu-alarm__form .fuyu-alarm__button");
  assert.equal(view.find(".fuyu-alarm__form"), null);
});

test("antigravity-approval: refused lines are joined with the list that came back, and saving again keeps both", async (t) => {
  const state = (allowPrefixes, updatedAt) => ({ config: { ...APPROVAL_CONFIG, mode: "strict", allowPrefixes }, settingsLost: false, ai: null, installed: true, problem: null, recent: [], updatedAt });
  let saved = state([], 1);
  const sent = [];
  const view = await open(t, "antigravity-approval", "settings.tsx", "settings.section/v1", {
    [APPROVAL.state]: () => saved,
    [APPROVAL.setConfig]: ({ allowPrefixes }) => {
      sent.push(allowPrefixes);
      if (sent.length === 1) {
        saved = state(["ls", "git status"], 2);
        refuse();
      }
      return (saved = state(allowPrefixes, 3));
    },
  });
  await view.input("textarea", "pnpm test");
  await leave(view, view.find("textarea"));
  assert.equal(view.find("textarea").value, "ls\ngit status\npnpm test");
  await leave(view, view.find("textarea"));
  assert.deepEqual(sent, [["pnpm test"], ["ls", "git status", "pnpm test"]]);
});

test("image-host: a refused address stays in its box and is sent again", async (t) => {
  let refused = true;
  const state = (config, at) => ({ ...IMAGE_HOST_STATE, config: { ...IMAGE_HOST_STATE.config, ...config }, at });
  const view = await open(t, "image-host", "settings.tsx", "settings.section/v1", {
    [IMAGE_HOST.state]: () => state({}, 1),
    [IMAGE_HOST.setConfig]: (patch) => (refused ? refuse("file-not-saved") : state(patch, 3)),
  });
  const box = () => view.find('input[placeholder="https://…"]');
  await view.input(box(), "https://s3.example.com");
  await leave(view, box());
  assert.equal(box().value, "https://s3.example.com");
  assert.ok(view.text().includes(REFUSED));
  await view.emit("state", state({ endpoint: "https://old.example.com" }, 2));
  assert.equal(box().value, "https://s3.example.com", "also when the saved settings come back later");
  refused = false;
  await leave(view, box());
  assert.equal(box().value, "https://s3.example.com");
  assert.ok(!view.text().includes(REFUSED));
});

const CITY = { id: "c1", query: "杭州", name: "杭州", region: "浙江", country: "中国", latitude: 30.27, longitude: 120.15 };
const weather = {
  config: { ...WEATHER_CONFIG, cities: [CITY], activeCityId: CITY.id },
  activeCityId: CITY.id,
  place: null, forecast: null, aqi: null, fetchedAt: null, primaryPlace: null, primaryForecast: null, primaryAqi: null, sourceUsed: null, fallbackFrom: null, loading: false, problem: null, updatedAt: 1,
};

test("weather: a refused save is told as such and the page shows what is really saved", async (t) => {
  const view = await open(t, "weather", "settings.tsx", "settings.section/v1", {
    [WEATHER.getState]: () => ({ ...weather, updatedAt: 2 }),
    [WEATHER.removeCity]: () => refuse(),
    [WEATHER.setConfig]: () => refuse("file-not-saved"),
  });
  await view.click('button[aria-label="移除城市"]');
  assert.ok(view.text().includes(REFUSED), view.text());
  assert.ok(!view.text().includes("没有回应"));
  assert.ok(view.text().includes("杭州"));
});

test("github-issues: no answer reads as GitHub being out of reach, a refused save in the host's words", async (t) => {
  let fail = () => refuse("timeout", "plugin.call got no answer in 10000 ms");
  const view = await open(t, "github-issues", "settings.tsx", "settings.section/v1", {
    [ISSUES.getState]: () => refuse("timeout", "plugin.call got no answer in 10000 ms"),
    [ISSUES.addRepo]: () => fail(),
  });
  const add = async () => {
    await view.input(".fuyu-gh-set__input", "octocat/Hello-World");
    await view.click(".fuyu-gh-set__button.is-primary");
  };
  await add();
  assert.ok(view.text().includes("连不上 GitHub，检查网络后再试。"));
  assert.ok(!view.text().includes("plugin.call"));
  fail = () => refuse();
  await add();
  assert.ok(view.text().includes(REFUSED));
});
