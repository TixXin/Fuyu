import assert from "node:assert/strict";
import { test } from "node:test";
import { createPairPrompt } from "../../../plugins/v3/official/mobile-bridge/src/pairPrompt.ts";

test("S-07d: createPairPrompt never auto-opens the Settings window when notice and activity surfaces are unavailable", async () => {
  let settingsOpened = 0;
  let changedCount = 0;
  const ctx = {
    activities: {
      start: async () => {
        throw new Error("island strip unavailable");
      },
      remove: async () => undefined,
      onPress: () => undefined,
    },
    settings: {
      open: async () => {
        settingsOpened += 1;
      },
    },
    setTimeout: () => async () => undefined,
  };
  const notices = {
    notify: async () => ({ shown: false }),
    on: () => undefined,
  };
  const prompt = createPairPrompt(ctx, () => {
    changedCount += 1;
  }, notices);

  const asking = prompt.ask({
    deviceId: "phone-untrusted-01",
    name: "Stranger Phone",
    publicKey: "pk",
    code: "123456",
    link: "lan",
    signal: new AbortController().signal,
  });
  await new Promise((resolve) => setTimeout(resolve, 20));

  assert.equal(settingsOpened, 0);
  assert.ok(changedCount >= 1);
  assert.equal(prompt.view()?.code, "123456");
  assert.equal(prompt.answer(false), true);
  assert.equal(await asking, false);
  assert.equal(settingsOpened, 0);
});

test("R-3: clicking a stale notification or activity button never answers a newer pair request", async () => {
  const cards = [];
  const activities = [];
  let onNoticeAction = null;
  let onActivityPress = null;
  const ctx = {
    activities: {
      start: async (id, spec) => {
        activities.push({ id, spec });
      },
      remove: async () => undefined,
      onPress: (fn) => {
        onActivityPress = fn;
      },
    },
    setTimeout: () => async () => undefined,
  };
  let showNotice = true;
  const notices = {
    notify: async (params) => {
      cards.push(params);
      return { shown: showNotice };
    },
    on: (_event, listener) => {
      onNoticeAction = listener;
    },
  };
  const prompt = createPairPrompt(ctx, () => undefined, notices);

  const firstAbort = new AbortController();
  const first = prompt.ask({ deviceId: "p1", name: "Phone A", publicKey: "pk1", code: "111111", link: "lan", signal: firstAbort.signal });
  await new Promise((resolve) => setImmediate(resolve));
  firstAbort.abort();
  assert.equal(await first, false);

  const second = prompt.ask({ deviceId: "p2", name: "Phone B", publicKey: "pk2", code: "222222", link: "lan", signal: new AbortController().signal });
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(cards.length, 2);
  onNoticeAction({ pluginId: "@fuyu/mobile-bridge", action: cards[0].actions[0] });
  onNoticeAction({ pluginId: "@fuyu/mobile-bridge", action: cards[0].actions[1] });
  assert.equal(prompt.view()?.code, "222222", "stale notification buttons are ignored");
  onNoticeAction({ pluginId: "@fuyu/mobile-bridge", action: cards[1].actions[0] });
  assert.equal(await second, true);

  showNotice = false;
  const thirdAbort = new AbortController();
  const third = prompt.ask({ deviceId: "p3", name: "Phone C", publicKey: "pk3", code: "333333", link: "lan", signal: thirdAbort.signal });
  await new Promise((resolve) => setImmediate(resolve));
  thirdAbort.abort();
  assert.equal(await third, false);

  const fourth = prompt.ask({ deviceId: "p4", name: "Phone D", publicKey: "pk4", code: "444444", link: "lan", signal: new AbortController().signal });
  await new Promise((resolve) => setImmediate(resolve));
  onActivityPress({ id: "pair-request", button: activities[0].spec.buttons[0].id });
  assert.equal(prompt.view()?.code, "444444", "stale activity buttons are ignored");
  onActivityPress({ id: "pair-request", button: activities[1].spec.buttons[0].id });
  assert.equal(await fourth, true);
});
