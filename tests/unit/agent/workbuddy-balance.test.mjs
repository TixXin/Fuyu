import assert from "node:assert/strict";
import test from "node:test";
import { cleanBalance, balanceDigest } from "../../../plugins/v3/official/mobile-bridge/src/agentUsageBalance.ts";
import { normalizeUsageReport } from "../../../src/desktop/ui/features/agent-status/host/sources.mjs";
import { creditRingSpec } from "../../../src/desktop/ui/features/agent-status/usageRings.ts";
import { workbuddyBalanceEn as en, workbuddyBalanceZhCN as zh } from "../../../src/desktop/ui/i18n/sections/workbuddyBalance.ts";
import { balanceLines, balanceShare, balanceView, mayHaveBalance, readsBalance, withBalance } from "../../../src/desktop/ui/lib/agent-usage/balance.ts";
import { cleanUsageBalance } from "../../../src/mobile/src/core/agentUsageExtra.ts";

const ready = { state: "ready", remaining: 3394.28, total: 4000, used: 605.72, unlimited: false, parts: { base: 500, gift: 0, purchased: 0, reward: 2894.28 }, plan: null, updatedAt: 1_800_000_000_000 };
const nothing = { ...ready, remaining: null, total: null, used: null, parts: null, updatedAt: null };
const usage = { provider: "workbuddy", updatedAt: 1, source: null, available: null, credits: { today: 1, sevenDay: 2, total: 3, totalTokens: 4, sessions: 1 }, wallets: [], editions: ["cn"], error: null };

test("the credits left are on until the user turns them off, and only the Chinese edition has them", () => {
  assert.equal(readsBalance({}), true);
  assert.equal(readsBalance({ workbuddyBalance: false }), false);
  assert.equal(mayHaveBalance(usage), true);
  assert.equal(mayHaveBalance({ ...usage, editions: ["ai"] }), false);
  assert.equal(mayHaveBalance({ ...usage, editions: undefined }), false);
  assert.equal(withBalance({ ...usage, balance: ready }, false, ready).balance, undefined, "a number read before the switch went off is not shown");
  assert.equal(withBalance({ ...usage, balance: nothing }, true, ready).balance, ready);
  assert.equal(withBalance({ ...usage, balance: ready }, true).balance, ready);
  const later = { ...ready, remaining: 3000, updatedAt: ready.updatedAt + 60_000 };
  assert.equal(withBalance({ ...usage, balance: ready }, true, later).balance, later, "the number just read wins over the older one in the list");
  assert.equal(withBalance({ ...usage, balance: later }, true, ready).balance, later, "a number kept from an earlier visit gives way to a newer one");
  assert.equal(withBalance({ ...usage, balance: ready }, true, { ...nothing, state: "signedOut" }).balance.state, "signedOut", "the reason nothing could be read is still shown");
});

test("an unknown balance is a reason in words, never a zero", () => {
  for (const text of [zh, en]) {
    for (const state of Object.keys(text.missing)) {
      const view = balanceView({ ...nothing, state }, text);
      assert.equal(view.value, null, state);
      assert.ok(view.full && view.brief && !/\d/.test(view.full + view.brief), `${state}: ${view.full}`);
    }
  }
  for (const [text, open] of [[zh, /打开|没开/], [en, /Open WorkBuddy|closed/]]) {
    const view = balanceView({ ...nothing, state: "notConnected" }, text);
    assert.doesNotMatch(`${view.brief}\n${view.full}`, open, "an open WorkBuddy is not called closed");
  }
  const kept = balanceView({ ...ready, parts: null, state: "saved", updatedAt: Date.now() }, zh);
  assert.match(kept.brief, /^[^/]*\d{2}:\d{2}.* 的结果 · 还没刷新$/, "a number kept from before a restart says when it was read");
  const yesterday = Date.now() - 25 * 3_600_000;
  const day = new Date(yesterday).toLocaleDateString([], { month: "numeric", day: "numeric" });
  assert.ok(balanceView({ ...ready, state: "saved", updatedAt: yesterday }, zh).brief.startsWith(day), "a number from another day also says which day");
  assert.equal(balanceView({ ...ready, remaining: 0 }, zh).value, "0", "a real zero is still a zero");
  assert.equal(balanceView({ ...nothing, unlimited: true }, zh).value, "不限额");
  assert.match(balanceView({ ...ready, state: "rateLimited" }, zh).full, /^可用积分 3,394 · 已用 606 · .+ 的结果 · 稍后再查 · 基础 500 · 奖励 2,894$/);
});

test("the used credits come with the credits left only when both are known", () => {
  assert.equal(balanceView({ ...ready, remaining: 3404, used: 596 }, zh).full, "可用积分 3,404 · 已用 596 · 基础 500 · 奖励 2,894");
  assert.equal(balanceView({ ...ready, remaining: 3404, used: 596 }, en).used, "596 used");
  assert.equal(balanceView({ ...ready, total: null, used: null }, zh).full, "可用积分 3,394 · 基础 500 · 奖励 2,894");
  assert.equal(balanceView({ ...nothing, unlimited: true, used: 12 }, zh).used, null);
  assert.deepEqual(balanceLines({ ...ready, remaining: 3404, used: 596 }, zh, (label) => label).slice(0, 2), [{ text: "可用积分", value: "3,404" }, { text: "已用（共 4,000）", value: "596" }]);
  assert.deepEqual(balanceLines({ ...ready, parts: null, total: null, used: null }, zh, (label) => label), [{ text: "可用积分", value: "3,394" }]);
});

test("the ring shows the share left only when the total is known", () => {
  const credit = (balance) => ({ kind: "credits", today: 5, sevenDay: 40, balance });
  assert.equal(creditRingSpec(credit(ready), "dualArc", "remaining").dash.toFixed(1), "84.9");
  assert.equal(creditRingSpec(credit(ready), "dualArc", "used").dash, 100);
  assert.equal(creditRingSpec(credit({ ...nothing, unlimited: true }), "dualArc", "remaining").dash, 0);
  assert.equal(creditRingSpec(credit(nothing), "dualArc", "remaining").dash, 100);
  assert.equal(balanceShare({ ...ready, total: 0 }), null);
});

test("a phone gets the number, when it was read and nothing else", () => {
  const credits = { today: 1, sevenDay: 2, total: 3, totalTokens: 4, sessions: 1 };
  const report = { updatedAt: 1, fiveHour: null, sevenDay: null, models: [], plan: null, source: "workbuddy", error: null };
  const left = { remaining: 12.345, unlimited: false, updatedAt: 9 };
  const sent = normalizeUsageReport({ ...report, balance: { credits, creditsLeft: { ...left, ticket: "secret" } } }).balance;
  assert.deepEqual(sent, { credits, creditsLeft: left });
  const bridged = cleanBalance({ credits, creditsLeft: { ...left, ticket: "secret" } });
  assert.deepEqual(bridged, { credits, creditsLeft: { ...left, remaining: 12.35 } });
  assert.deepEqual(cleanUsageBalance(bridged), bridged);
  assert.deepEqual(cleanUsageBalance({ credits, creditsLeft: { unlimited: true, updatedAt: 9 } }), { credits, creditsLeft: { unlimited: true, updatedAt: 9 } });
  for (const clean of [cleanBalance, cleanUsageBalance]) assert.deepEqual(clean({ credits, creditsLeft: { unlimited: false, updatedAt: 9 } }), { credits });
  assert.notDeepEqual(balanceDigest(bridged), balanceDigest({ credits }));
  assert.deepEqual(balanceDigest(bridged), balanceDigest({ ...bridged, creditsLeft: { ...bridged.creditsLeft, updatedAt: 10 } }), "reading the same number again does not wake the phone");
});
