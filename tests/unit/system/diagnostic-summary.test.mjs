import assert from "node:assert/strict";
import test from "node:test";
import {
  buildPrefilledIssueUrl,
  DIAGNOSTIC_ACK_STORAGE_KEY,
  GITHUB_ISSUES_NEW_URL,
  parseAckTimestamp,
  shouldShowRecentCrashNotice,
} from "../../../src/desktop/ui/lib/crash-report/diagnostics.ts";

test("parseAckTimestamp accepts positive integer timestamps and rejects invalid inputs", () => {
  assert.equal(parseAckTimestamp("1700000000123"), 1700000000123);
  assert.equal(parseAckTimestamp(" 1700000000.9 "), 1700000000);
  assert.equal(parseAckTimestamp("0"), null);
  assert.equal(parseAckTimestamp("-10"), null);
  assert.equal(parseAckTimestamp("not-a-number"), null);
  assert.equal(parseAckTimestamp(null), null);
});

test("shouldShowRecentCrashNotice triggers only when a newer crash timestamp exists", () => {
  assert.equal(shouldShowRecentCrashNotice(null, null), false);
  assert.equal(shouldShowRecentCrashNotice(0, null), false);
  assert.equal(shouldShowRecentCrashNotice(1000, null), true);
  assert.equal(shouldShowRecentCrashNotice(1000, 1000), false);
  assert.equal(shouldShowRecentCrashNotice(1000, 1200), false);
  assert.equal(shouldShowRecentCrashNotice(1500, 1200), true);
  assert.equal(DIAGNOSTIC_ACK_STORAGE_KEY, "fuyu-crash-notice-ack-at");
});

test("buildPrefilledIssueUrl formats zh-CN and en GitHub issue links with sanitized markdown", () => {
  const summary = {
    fingerprint: "FuyuDiag v0.3.16-beta.10 macos-aarch64 gpu=auto safe=0",
    latestLogFile: "crash.log",
    markdown: "`FuyuDiag v0.3.16-beta.10 macos-aarch64 gpu=auto safe=0`\n\n## Environment\n- App: Fuyu v0.3.16-beta.10",
  };
  const zhUrl = new URL(buildPrefilledIssueUrl(summary, "zh-CN", "TypeError: boom"));
  assert.equal(`${zhUrl.origin}${zhUrl.pathname}`, GITHUB_ISSUES_NEW_URL);
  assert.equal(zhUrl.searchParams.get("title"), "[崩溃反馈] crash.log");
  assert.ok(zhUrl.searchParams.get("body")?.includes("TypeError: boom"));
  assert.ok(zhUrl.searchParams.get("body")?.includes(summary.fingerprint));

  const enUrl = new URL(buildPrefilledIssueUrl(summary, "en"));
  assert.equal(enUrl.searchParams.get("title"), "[Crash report] crash.log");
  assert.ok(enUrl.searchParams.get("body")?.includes("Sanitized diagnostic summary"));
});

test("buildPrefilledIssueUrl truncates oversized summaries safely with a clipboard reminder", () => {
  const summary = {
    fingerprint: "FuyuDiag v0.3.16-beta.10 windows-x86_64 gpu=warp safe=2",
    latestLogFile: "plugin-host-errors.log",
    markdown: "x".repeat(7500),
  };
  const url = new URL(buildPrefilledIssueUrl(summary, "en"));
  const body = url.searchParams.get("body") ?? "";
  assert.ok(body.length <= 3700, `body too long for query URL: ${body.length}`);
  assert.ok(body.includes("copied to your clipboard"));
});
