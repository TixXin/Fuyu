import assert from "node:assert/strict";
import test from "node:test";
import { claudeGap, claudeRecheck } from "../../../src/desktop/ui/features/agent-status/claudeGap.ts";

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

test("opening the page starts Claude Code only when that could help", () => {
  const how = (usage) => claudeRecheck(claudeGap(usage, NOW));
  assert.equal(how(failed("noCredentials")), "read", "signed out: only look whether a login appeared");
  assert.equal(how(failed("network")), "ask");
  assert.equal(how(reading(2_000)), "ask");
  assert.equal(how(failed("rateLimited")), "none");
  assert.equal(how(reading(NOW + 1)), "none");
});
