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
