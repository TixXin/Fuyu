import assert from "node:assert/strict";
import test from "node:test";
import { en } from "../../../src/mobile/src/i18n/en.ts";
import { fill } from "../../../src/mobile/src/i18n/format.ts";
import { zh } from "../../../src/mobile/src/i18n/zh.ts";
import {
  approvalErrorKey,
  buildDecideRequest,
  buildSessionAllowConfirm,
  readSessionAllow,
  sessionAllowScope,
} from "../../../src/mobile/src/ui/approvals/sessionAllow.ts";

const translate = (lang) => (key, values) => fill((lang === "zh" ? zh : en)[key], values);

const SAMPLE_ALLOW = {
  id: "rule:Bash(npm test:*)",
  kind: "commandPrefix",
  summary: {
    "zh-CN": "本会话里所有 npm test 开头的命令",
    en: "Commands starting with npm test in this session",
  },
  rule: "Bash(npm test:*)",
};

test("readSessionAllow accepts well-formed scopes and rejects missing, malformed or control-character payloads", () => {
  assert.deepEqual(readSessionAllow(SAMPLE_ALLOW), SAMPLE_ALLOW);
  assert.deepEqual(
    readSessionAllow({ id: " mode:acceptEdits ", kind: "acceptEdits", summary: { "zh-CN": "本会话里改文件不再问" } }),
    {
      id: "mode:acceptEdits",
      kind: "acceptEdits",
      summary: { "zh-CN": "本会话里改文件不再问", en: "本会话里改文件不再问" },
    },
  );
  for (const invalid of [
    null,
    undefined,
    "rule:Bash",
    [],
    { id: "", kind: "commandPrefix", summary: { "zh-CN": "ok", en: "ok" } },
    { id: "bad\nid", kind: "commandPrefix", summary: { "zh-CN": "ok", en: "ok" } },
    { id: "x".repeat(257), kind: "commandPrefix", summary: { "zh-CN": "ok", en: "ok" } },
    { id: "rule:1", kind: "everything", summary: { "zh-CN": "ok", en: "ok" } },
    { id: "rule:1", kind: "commandPrefix", summary: { "zh-CN": "   ", en: "" } },
  ]) {
    assert.equal(readSessionAllow(invalid), null);
  }
});

test("sessionAllowScope and buildSessionAllowConfirm include exact scope, session title and computer name in both languages", () => {
  const allowed = readSessionAllow(SAMPLE_ALLOW);
  assert.equal(sessionAllowScope(allowed, "zh"), "本会话里所有 npm test 开头的命令");
  assert.equal(sessionAllowScope(allowed, "en"), "Commands starting with npm test in this session");

  const zhPrompt = buildSessionAllowConfirm(
    { allow: allowed, lang: "zh", sessionTitle: "修登录超时", computerName: "办公室 MacBook" },
    translate("zh"),
  );
  assert.equal(zhPrompt.title, "本会话都允许？");
  assert.match(zhPrompt.body, /本会话里所有 npm test 开头的命令/);
  assert.match(zhPrompt.body, /Bash\(npm test:\*\)/);
  assert.match(zhPrompt.body, /修登录超时/);
  assert.match(zhPrompt.body, /办公室 MacBook/);
  assert.match(zhPrompt.body, /自动失效/);

  const enPrompt = buildSessionAllowConfirm(
    { allow: allowed, lang: "en", sessionTitle: "Fix login timeout", computerName: "Office MacBook" },
    translate("en"),
  );
  assert.equal(enPrompt.title, "Allow for this session?");
  assert.match(enPrompt.body, /Commands starting with npm test in this session/);
  assert.match(enPrompt.body, /Bash\(npm test:\*\)/);
  assert.match(enPrompt.body, /Fix login timeout/);
  assert.match(enPrompt.body, /Office MacBook/);
});

test("buildDecideRequest keeps single allow and deny payloads unchanged and rejects allowSession when scope id is missing or stale", () => {
  const item = { id: 18, sessionAllow: SAMPLE_ALLOW };
  assert.deepEqual(buildDecideRequest({ id: 18 }, "allow"), {
    ok: true,
    payload: { id: 18, decision: "allow" },
  });
  assert.deepEqual(buildDecideRequest({ id: 18 }, "deny", { message: "  不要改配置  " }), {
    ok: true,
    payload: { id: 18, decision: "deny", message: "不要改配置" },
  });
  assert.deepEqual(buildDecideRequest(item, "allowSession", { sessionAllowId: "rule:Bash(npm test:*)" }), {
    ok: true,
    payload: { id: 18, decision: "allowSession", sessionAllowId: "rule:Bash(npm test:*)" },
  });

  assert.deepEqual(buildDecideRequest(item, "allowSession"), {
    ok: false,
    errorKey: "approvalScopeChanged",
  });
  assert.deepEqual(buildDecideRequest({ id: 18 }, "allowSession", { sessionAllowId: "rule:Bash(npm test:*)" }), {
    ok: false,
    errorKey: "approvalScopeChanged",
  });
  assert.deepEqual(
    buildDecideRequest(
      { id: 18, sessionAllow: { ...SAMPLE_ALLOW, id: "rule:Bash(rm -rf build)" } },
      "allowSession",
      { sessionAllowId: "rule:Bash(npm test:*)" },
    ),
    { ok: false, errorKey: "approvalScopeChanged" },
  );
  assert.deepEqual(buildDecideRequest(undefined, "allowSession", { sessionAllowId: "rule:Bash(npm test:*)" }), {
    ok: false,
    errorKey: "approvalScopeChanged",
  });
});

test("approvalErrorKey maps scope mismatch, missing grant and already-decided errors to dedicated copy", () => {
  assert.equal(approvalErrorKey("SCOPE_MISMATCH"), "approvalScopeChanged");
  assert.equal(approvalErrorKey("NOT_FOUND"), "approvalScopeChanged");
  assert.equal(approvalErrorKey("NOT_PERMITTED"), "approvalSessionNotGranted");
  assert.equal(approvalErrorKey("PERMISSION_DENIED"), "approvalSessionNotGranted");
  assert.equal(approvalErrorKey("ALREADY_DECIDED"), "approvalAlreadyDecided");
  assert.equal(approvalErrorKey("TIMEOUT"), null);
  assert.equal(approvalErrorKey(null), null);
});
