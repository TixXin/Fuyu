import assert from "node:assert/strict";
import test from "node:test";
import { en } from "../../../src/mobile/src/i18n/en.ts";
import { zh } from "../../../src/mobile/src/i18n/zh.ts";
import {
  canExpandOnWifi,
  chunkOutput,
  classifyToolOutputError,
  interpretToolOutputAnswer,
  supportsToolOutputMethod,
  supportsToolOutputProvider,
  toolOutputErrorKey,
  truncationNotice,
} from "../../../src/mobile/src/ui/session/toolOutput.ts";

test("desktop.about methods gate whether the full-output button is shown", () => {
  assert.equal(supportsToolOutputMethod(null), false);
  assert.equal(supportsToolOutputMethod(undefined), false);
  assert.equal(supportsToolOutputMethod({}), false);
  assert.equal(supportsToolOutputMethod({ methods: ["transcript.tail", "agents.sessions"] }), false);
  assert.equal(supportsToolOutputMethod({ methods: ["transcript.tail", "transcript.toolOutput"] }), true);
});

test("truncation notice picks wifi hint on relay and computer hint on direct links", () => {
  const relayText = "a".repeat(32 * 1024);
  const lanText = "b".repeat(256 * 1024);
  assert.equal(truncationNotice(false, relayText, "relay"), null);
  assert.deepEqual(truncationNotice(true, relayText, "relay"), { kind: "relayCapped", kb: 32 });
  assert.deepEqual(truncationNotice(true, relayText, null), { kind: "relayCapped", kb: 32 });
  assert.deepEqual(truncationNotice(true, lanText, "lan"), { kind: "directCapped", kb: 256 });
  assert.deepEqual(truncationNotice(true, lanText, "tailscale"), { kind: "directCapped", kb: 256 });
});

test("multi-byte UTF-8 text reports KB by encoded bytes rather than UTF-16 code units", () => {
  const chinese = "中".repeat(12 * 1024);
  const notice = truncationNotice(true, chinese, "relay");
  assert.deepEqual(notice, { kind: "relayCapped", kb: 36 });
});

test("missing result distinguishes unsupported agents from transcripts where the call is gone", () => {
  assert.equal(supportsToolOutputProvider("claudeCode"), true);
  assert.equal(supportsToolOutputProvider("claude"), true);
  assert.equal(supportsToolOutputProvider("codex"), true);
  assert.equal(supportsToolOutputProvider("cursor"), false);
  assert.equal(supportsToolOutputProvider("antigravity"), false);
  assert.deepEqual(interpretToolOutputAnswer({ found: false, output: "", totalBytes: 0, truncated: false }, "cursor", "lan"), {
    ok: false,
    reason: "unsupportedProvider",
  });
  assert.deepEqual(interpretToolOutputAnswer({ found: false, output: "", totalBytes: 0, truncated: false }, "claudeCode", "lan"), {
    ok: false,
    reason: "notFound",
  });
  assert.deepEqual(interpretToolOutputAnswer({ found: false, output: "", totalBytes: 0, truncated: false }, "codex", "relay"), {
    ok: false,
    reason: "notFound",
  });
});

test("found answer records sizes, truncation notice and whether switching to wifi can fetch more", () => {
  const body = "x".repeat(32 * 1024);
  const relayRes = interpretToolOutputAnswer({ found: true, output: body, totalBytes: 120 * 1024, truncated: true }, "claudeCode", "relay");
  assert.equal(relayRes.ok, true);
  if (!relayRes.ok) return;
  assert.equal(relayRes.data.shownKb, 32);
  assert.equal(relayRes.data.totalKb, 120);
  assert.deepEqual(relayRes.data.notice, { kind: "relayCapped", kb: 32 });
  assert.equal(canExpandOnWifi(relayRes.data, "relay"), false);
  assert.equal(canExpandOnWifi(relayRes.data, "lan"), true);
  assert.equal(canExpandOnWifi(relayRes.data, "tailscale"), true);

  const directRes = interpretToolOutputAnswer({ found: true, output: "y".repeat(256 * 1024), totalBytes: 400 * 1024, truncated: true }, "codex", "lan");
  assert.equal(directRes.ok, true);
  if (!directRes.ok) return;
  assert.deepEqual(directRes.data.notice, { kind: "directCapped", kb: 256 });
  assert.equal(canExpandOnWifi(directRes.data, "lan"), false);
});

test("RPC and transport failures map to distinct user-facing error reasons", () => {
  assert.equal(classifyToolOutputError(Object.assign(new Error("unknown method"), { code: "UNKNOWN_METHOD" }), true), "oldDesktop");
  assert.equal(classifyToolOutputError(Object.assign(new Error("missing"), { code: "METHOD_NOT_FOUND" }), true), "oldDesktop");
  assert.equal(classifyToolOutputError(Object.assign(new Error("closed"), { code: "DISCONNECTED" }), true), "offline");
  assert.equal(classifyToolOutputError(new Error("boom"), false), "offline");
  assert.equal(classifyToolOutputError(Object.assign(new Error("slow"), { code: "TIMEOUT" }), true), "timeout");
  assert.equal(classifyToolOutputError(Object.assign(new Error("gone"), { code: "NOT_FOUND" }), true), "notFound");
  assert.equal(classifyToolOutputError(new Error("other"), true), "failed");
  for (const reason of ["offline", "oldDesktop", "unsupportedProvider", "notFound", "timeout", "failed"]) {
    const key = toolOutputErrorKey(reason);
    assert.ok(zh[key]);
    assert.ok(en[key]);
  }
});

test("chunkOutput splits large multi-line and single-line outputs safely without losing text or surrogate pairs", () => {
  assert.deepEqual(chunkOutput(""), []);
  const lines = Array.from({ length: 105 }, (_, index) => `line-${index + 1}`);
  const multi = chunkOutput(lines.join("\n"), 40, 2048);
  assert.equal(multi.length, 3);
  assert.equal(multi.map((chunk) => chunk.text).join("\n"), lines.join("\n"));
  assert.deepEqual(
    multi.map((chunk) => [chunk.startLine, chunk.endLine]),
    [
      [1, 40],
      [41, 80],
      [81, 105],
    ],
  );

  const emojiLine = "😀".repeat(60);
  const single = chunkOutput(emojiLine, 40, 65);
  assert.ok(single.length >= 2);
  assert.equal(single.map((chunk) => chunk.text).join(""), emojiLine);
  for (const chunk of single) {
    assert.equal(chunk.text.includes("\uFFFD"), false);
    const last = chunk.text.charCodeAt(chunk.text.length - 1);
    assert.equal(last >= 0xd800 && last <= 0xdbff, false);
  }
});
