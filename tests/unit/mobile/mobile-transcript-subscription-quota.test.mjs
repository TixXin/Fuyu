import assert from "node:assert/strict";
import { test } from "node:test";
import { MAX_SUBSCRIPTIONS_PER_PHONE, TranscriptFanout } from "../../../plugins/v3/official/mobile-bridge/src/handlers.ts";

function fanoutWithCounter() {
  const live = new Set();
  const services = {
    transcript: {
      subscribe: async (ref) => {
        if (live.size >= 32) throw Object.assign(new Error("too many"), { code: "rate-limited" });
        live.add(ref.sessionId);
      },
      unsubscribe: async (ref) => {
        live.delete(ref.sessionId);
      },
    },
  };
  return { live, fanout: new TranscriptFanout(services) };
}

const ref = (n) => ({ provider: "claude", sessionId: `s-${n}` });

test("one phone cannot hold more than its share of the shared subscription slots", async () => {
  const { live, fanout } = fanoutWithCounter();
  for (let n = 0; n < 40; n += 1) await fanout.subscribe("phone-a", ref(n));
  assert.equal(MAX_SUBSCRIPTIONS_PER_PHONE <= 8, true);
  assert.equal(live.size <= MAX_SUBSCRIPTIONS_PER_PHONE, true, "phone-a must not hold more than its own limit");
  await fanout.subscribe("phone-b", ref(100));
  assert.equal(live.has("s-100"), true, "another phone can still subscribe after phone-a hit its limit");
});

test("when a phone is at its limit the oldest subscription it holds is reclaimed, the newest ones stay", async () => {
  const { live, fanout } = fanoutWithCounter();
  for (let n = 0; n < MAX_SUBSCRIPTIONS_PER_PHONE; n += 1) await fanout.subscribe("phone-a", ref(n));
  await fanout.subscribe("phone-a", ref(0));
  await fanout.subscribe("phone-a", ref(50));
  assert.equal(live.has("s-1"), false, "the least recently used one went");
  assert.equal(live.has("s-0") && live.has("s-50"), true);
  assert.equal(live.size, MAX_SUBSCRIPTIONS_PER_PHONE);
});

test("a session two phones watch stays subscribed until both leave, and leaving frees the phone's slot", async () => {
  const { live, fanout } = fanoutWithCounter();
  await fanout.subscribe("phone-a", ref(1));
  await fanout.subscribe("phone-b", ref(1));
  await fanout.unsubscribe("phone-a", ref(1));
  assert.equal(live.has("s-1"), true);
  await fanout.unsubscribe("phone-b", ref(1));
  assert.equal(live.has("s-1"), false);
  for (let n = 0; n < MAX_SUBSCRIPTIONS_PER_PHONE; n += 1) await fanout.subscribe("phone-a", ref(n + 10));
  assert.equal(live.size, MAX_SUBSCRIPTIONS_PER_PHONE);
});
