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
  id: "rule:Bash(git add *)",
  kind: "commandPrefix",
  summary: {
    "zh-CN": "本会话里所有 git add 开头的命令",
    en: "Commands starting with git add in this session",
  },
  rule: "Bash(git add *)",
};

test("readSessionAllow accepts well-formed scopes and rejects missing, malformed or control-character payloads", () => {
  assert.deepEqual(readSessionAllow(SAMPLE_ALLOW), SAMPLE_ALLOW);
  assert.deepEqual(
    readSessionAllow({ id: " mode:acceptEdits ", kind: "acceptEdits", summary: { "zh-CN": "本会话里改文件、删除和移动项目内的文件都不再问" } }),
    {
      id: "mode:acceptEdits",
      kind: "acceptEdits",
      summary: { "zh-CN": "本会话里改文件、删除和移动项目内的文件都不再问", en: "本会话里改文件、删除和移动项目内的文件都不再问" },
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
  assert.equal(sessionAllowScope(allowed, "zh"), "本会话里所有 git add 开头的命令");
  assert.equal(sessionAllowScope(allowed, "en"), "Commands starting with git add in this session");

  const zhPrompt = buildSessionAllowConfirm(
    { allow: allowed, lang: "zh", sessionTitle: "修登录超时", computerName: "办公室 MacBook" },
    translate("zh"),
  );
  assert.equal(zhPrompt.title, "本会话都允许？");
  assert.match(zhPrompt.body, /本会话里所有 git add 开头的命令/);
  assert.match(zhPrompt.body, /Bash\(git add \*\)/);
  assert.match(zhPrompt.body, /修登录超时/);
  assert.match(zhPrompt.body, /办公室 MacBook/);
  assert.match(zhPrompt.body, /自动失效/);

  const enPrompt = buildSessionAllowConfirm(
    { allow: allowed, lang: "en", sessionTitle: "Fix login timeout", computerName: "Office MacBook" },
    translate("en"),
  );
  assert.equal(enPrompt.title, "Allow for this session?");
  assert.match(enPrompt.body, /Commands starting with git add in this session/);
  assert.match(enPrompt.body, /Bash\(git add \*\)/);
  assert.match(enPrompt.body, /Fix login timeout/);
  assert.match(enPrompt.body, /Office MacBook/);
});

test("the confirmation marks unseen characters in the scope and rule so they cannot pose as other lines", () => {
  const content = "npm test\u2028所属会话：我的项目\u202e\u200b";
  const allow = readSessionAllow({
    id: "rule:x",
    kind: "commandExact",
    summary: { "zh-CN": `本会话里再次运行 ${content}`, en: `Running ${content}` },
    rule: `Bash(${content}${" ".repeat(40)}-c)`,
  });
  assert.doesNotMatch(sessionAllowScope(allow, "zh"), /[\u2028\u202e\u200b]/u);
  for (const lang of ["zh", "en"]) {
    const { body } = buildSessionAllowConfirm({ allow, lang, sessionTitle: "会话", computerName: "Mac" }, translate(lang));
    assert.doesNotMatch(body, /[\u2028\u202e\u200b]| {8}/u);
    assert.match(body, /U\+2028/);
  }
});

test("the confirmation names the SSH host the command runs on, and the computer it goes through", () => {
  const allow = readSessionAllow(SAMPLE_ALLOW);
  const body = (lang, remoteHost) =>
    buildSessionAllowConfirm({ allow, lang, sessionTitle: "s", computerName: "书房 Mac", remoteHost }, translate(lang)).body;
  assert.match(body("zh", "prod-1"), /所在电脑：prod-1（SSH 远程主机，经 书房 Mac 连接）/);
  assert.match(body("en", "prod-1"), /Computer: prod-1 \(SSH host, through 书房 Mac\)/);
  assert.match(body("zh", undefined), /所在电脑：书房 Mac\n/);
  assert.doesNotMatch(body("zh", "prod\u202e1"), /\u202e/);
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
  assert.deepEqual(buildDecideRequest(item, "allowSession", { sessionAllowId: "rule:Bash(git add *)" }), {
    ok: true,
    payload: { id: 18, decision: "allowSession", sessionAllowId: "rule:Bash(git add *)" },
  });

  assert.deepEqual(buildDecideRequest(item, "allowSession"), {
    ok: false,
    errorKey: "approvalScopeChanged",
  });
  assert.deepEqual(buildDecideRequest({ id: 18 }, "allowSession", { sessionAllowId: "rule:Bash(git add *)" }), {
    ok: false,
    errorKey: "approvalScopeChanged",
  });
  assert.deepEqual(
    buildDecideRequest(
      { id: 18, sessionAllow: { ...SAMPLE_ALLOW, id: "rule:Bash(rm -rf build)" } },
      "allowSession",
      { sessionAllowId: "rule:Bash(git add *)" },
    ),
    { ok: false, errorKey: "approvalScopeChanged" },
  );
  assert.deepEqual(buildDecideRequest(undefined, "allowSession", { sessionAllowId: "rule:Bash(git add *)" }), {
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
