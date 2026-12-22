import assert from "node:assert/strict";
import test from "node:test";
import { claudeGap, watchesClaude, withClaudeReread } from "../../../src/desktop/ui/features/agent-status/claudeGap.ts";
import { asksClaude } from "../../../src/desktop/ui/lib/agent-usage/staleCheck.ts";

const NOW = 10_000_000;
const empty = { updatedAt: null, fiveHour: null, sevenDay: null, models: [], plan: null };
const failed = (kind, rest = empty) => ({ ...rest, error: { kind, message: "" } });
const reading = (resetsAt) => ({ ...empty, updatedAt: 1_000, fiveHour: { name: "", used: 40, resetsAt } });

test("each reason Claude has no usage is told apart", () => {
  const reason = (usage) => claudeGap(usage, NOW)?.reason;
  assert.equal(reason(failed("noCredentials")), "signIn");
  assert.equal(reason(failed("loginRequired", reading(2_000))), "signIn", "an old reading does not hide the sign-in step");
  assert.equal(reason(failed("network")), "offline");
  assert.equal(reason(failed("noProxy")), "offline");
  assert.equal(reason(failed("tokenExpired")), "failed");
  assert.equal(reason(reading(2_000)), "expired");
  assert.equal(reason(empty), "noData");
  assert.equal(reason(null), "noData");
});

test("nothing is said while usage is live or not read yet", () => {
  assert.equal(claudeGap(reading(NOW + 1), NOW), null);
  assert.equal(claudeGap(failed("network", reading(NOW + 1)), NOW), null, "a failed check behind live numbers stays quiet");
  assert.equal(claudeGap(null, 0), null);
});

test("the page looks again by itself only while something is missing and stale checks are on", () => {
  const watches = (usage, askWhenStale = true) => watchesClaude(claudeGap(usage, NOW), askWhenStale);
  assert.equal(watches(failed("noCredentials")), true);
  assert.equal(watches(failed("network")), true);
  assert.equal(watches(reading(2_000)), true);
  assert.equal(watches(failed("rateLimited")), false);
  assert.equal(watches(reading(NOW + 1)), false);
  assert.equal(watches(null, false), false, "with stale checks off there is nothing to wait for");
  assert.equal(watches(failed("network"), false), false);
});

test("Claude is asked again when either way of asking is on", () => {
  assert.equal(asksClaude({}), true);
  assert.equal(asksClaude({ askWhenStale: false }), false);
  assert.equal(asksClaude({ askWhenStale: false, askAnthropic: true }), true);
});

test("a Claude reread replaces only Claude, and an answer asked earlier never covers a later one", () => {
  const codex = reading(NOW + 5);
  const usages = { claude: failed("noCredentials"), codex, others: {}, credits: {}, cost: null, claudeAskedAt: 100, readAt: 400 };
  const reread = (askedAt) => ({ claude: reading(NOW + 1), askedAt, readAt: 300 });
  const shown = withClaudeReread(usages, reread(200));
  assert.equal(claudeGap(shown.claude, shown.readAt), null, "a slow full read asked before the reread does not bring the old error back");
  assert.equal(shown.codex, codex);
  assert.equal(shown.readAt, 400);
  assert.equal(withClaudeReread(usages, reread(50)), usages);
  assert.equal(withClaudeReread(usages, null), usages);
  const unasked = withClaudeReread({ ...usages, claudeAskedAt: undefined }, reread(200));
  assert.equal(claudeGap(unasked.claude, unasked.readAt), null, "the request clock is not compared with the wall clock");
  assert.equal(unasked.readAt, 400);
  const off = { ...usages, claude: null, claudeAskedAt: undefined, readAt: 0 };
  assert.equal(withClaudeReread(off, reread(200)), off, "usage that is switched off stays empty");
});
