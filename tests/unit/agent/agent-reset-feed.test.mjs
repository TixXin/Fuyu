import assert from "node:assert/strict";
import test from "node:test";
import { quotaAlertText } from "../../../src/desktop/ui/features/agent-status/quotaAlerts.ts";
import {
  activeBannerEvents,
  matchesResetSubscription,
  officialResetActionUrl,
  officialResetText,
} from "../../../src/desktop/ui/features/agent-status/reset-feed/model.ts";
import {
  DEFAULT_OFFICIAL_RESET_SETTINGS,
  normalizeOfficialResetSettings,
} from "../../../src/desktop/ui/features/agent-status/reset-feed/storage.ts";
import { en as agentEn, zhCN as agentZh } from "../../../src/desktop/ui/i18n/sections/agent.ts";

const NOW = 1_796_828_400_000;

const makeEvent = (patch = {}) => ({
  id: "antigravity:x:2129336314948681895",
  provider: "antigravity",
  kind: "globalResetCompleted",
  confidence: "confirmed",
  announcedAt: NOW - 2 * 3_600_000,
  effectiveAt: null,
  expiresAt: null,
  plans: ["all"],
  models: ["gemini"],
  title: "Resetting Gemini quota for everyone!",
  summary: "Antigravity reached 5M weekly users.",
  sourceUrl: "https://x.com/_mohansolo/status/2129336314948681895",
  redeemUrl: null,
  sourceAuthor: "_mohansolo",
  sourceName: "allresets.com",
  leadMinutes: null,
  ...patch,
});

test("official reset subscription settings default off and normalize safely", () => {
  assert.deepEqual(normalizeOfficialResetSettings(null), DEFAULT_OFFICIAL_RESET_SETTINGS);
  assert.equal(DEFAULT_OFFICIAL_RESET_SETTINGS.enabled, false);
  const read = normalizeOfficialResetSettings({
    enabled: true,
    providers: { codex: false, claude: "yes" },
    events: { scheduled: false },
    intervalMinutes: 99,
    pushImmediately: false,
  });
  assert.deepEqual(read, {
    enabled: true,
    providers: { codex: false, antigravity: true, claude: true },
    events: { completed: true, scheduled: false, banked: true },
    intervalMinutes: 15,
    pushImmediately: false,
    codexOfficialUsage: false,
  });
});

test("subscription filtering respects provider toggles, hidden agents, and event kinds", () => {
  const on = { ...DEFAULT_OFFICIAL_RESET_SETTINGS, enabled: true };
  assert.equal(matchesResetSubscription(makeEvent(), DEFAULT_OFFICIAL_RESET_SETTINGS, []), false);
  assert.equal(matchesResetSubscription(makeEvent(), on, []), true);
  assert.equal(matchesResetSubscription(makeEvent(), on, ["antigravity"]), false);
  assert.equal(matchesResetSubscription(makeEvent({ provider: "claude" }), on, ["claudeCode"]), false);
  assert.equal(
    matchesResetSubscription(makeEvent({ kind: "globalResetScheduled" }), { ...on, events: { ...on.events, scheduled: false } }, []),
    false,
  );
  assert.equal(
    matchesResetSubscription(makeEvent({ kind: "bankedResetExpiring" }), { ...on, events: { ...on.events, banked: false } }, []),
    false,
  );
});

test("active banner picks recent global resets and soon-expiring offers, capped at two", () => {
  const on = { ...DEFAULT_OFFICIAL_RESET_SETTINGS, enabled: true };
  const recent = makeEvent({ id: "agy:1", announcedAt: NOW - 3_600_000 });
  const old = makeEvent({ id: "codex:old", provider: "codex", announcedAt: NOW - 48 * 3_600_000 });
  const expiredOffer = makeEvent({
    id: "claude:expired",
    provider: "claude",
    kind: "bankedResetGranted",
    announcedAt: NOW - 10 * 86_400_000,
    expiresAt: NOW - 1_000,
    redeemUrl: "https://clau.de/reset",
  });
  const expiringOffer = makeEvent({
    id: "claude:soon",
    provider: "claude",
    kind: "bankedResetGranted",
    announcedAt: NOW - 28 * 86_400_000,
    expiresAt: NOW + 24 * 3_600_000,
    redeemUrl: "https://clau.de/reset",
  });
  const scheduled = makeEvent({
    id: "codex:sched",
    provider: "codex",
    kind: "globalResetScheduled",
    announcedAt: NOW - 3_600_000,
    effectiveAt: NOW + 45 * 60_000,
  });
  const snapshot = {
    events: [recent, old, expiredOffer, expiringOffer, scheduled],
    checkedAt: NOW,
    lastOkAt: NOW,
    source: "allresets.com",
    error: null,
  };
  const shown = activeBannerEvents(snapshot, on, [], NOW);
  assert.deepEqual(shown.map((item) => item.id), ["codex:sched", "claude:soon"]);
  assert.equal(officialResetActionUrl(expiringOffer), "https://clau.de/reset");
  assert.equal(officialResetActionUrl(recent), "https://x.com/_mohansolo/status/2129336314948681895");
});

test("official reset and Antigravity 3P labels format in zhCN and en", () => {
  const provisional = makeEvent({ provider: "codex", confidence: "provisional" });
  assert.ok(officialResetText(provisional, agentZh.officialReset, NOW).label.startsWith("疑似："));
  assert.ok(officialResetText(provisional, agentEn.officialReset, NOW).label.startsWith("Unconfirmed:"));

  const popup = quotaAlertText({ kind: "officialReset", event: makeEvent() }, agentZh.quota, agentZh.officialReset);
  assert.equal(popup.short, "官网重置");
  assert.ok(popup.label.includes("Antigravity"));

  const agy3p = quotaAlertText({ kind: "low", agent: "antigravity", window: "3p5h", used: 88, resetsAt: null }, agentZh.quota);
  assert.equal(agy3p.label, "Antigravity 第三方 5 小时额度已用 88%");
});
