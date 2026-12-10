import assert from "node:assert/strict";
import { test } from "node:test";
import { START_TOOL, afterStartNote, sessionStartHook, startedSession, titleProblem } from "../../../scripts/gate/sessionStart.mjs";

test("accepts the sidebar title styles", () => {
  for (const title of ["C258 展开面板首页策略", "E113.6 手机远控 App（先出计划）", "[修复] 回归页菜单焦点偶发失败", "[开发] test:changed 补跑类型", "#1878 日历同步失败提醒崩溃修复", "[C135.1] Windows DXGI 采集与玻璃", "[问答] 疑问", "[总管] 调度"]) {
    assert.equal(titleProblem(title), null, title);
  }
});

test("rejects titles without a prefix or Chinese subject", () => {
  for (const title of ["test:changed 补跑 tsc、clippy 和行数检查", "修 agent-sessions-interact 菜单焦点偶发", "[fix] menu focus flake", "[随便] 不在名单里的分类", "C258", "", undefined]) {
    assert.match(titleProblem(title), /不合规矩/, String(title));
  }
});

test("blocks a start with a bad title before it runs", () => {
  const result = sessionStartHook({ hook_event_name: "PreToolUse", tool_name: START_TOOL, tool_input: { initiation: "user_asked", title: "修菜单焦点" } });
  assert.match(result.deny, /编号 中文主题/);
  assert.equal(sessionStartHook({ hook_event_name: "PreToolUse", tool_name: START_TOOL, tool_input: { title: "[修复] 菜单焦点偶发" } }), null);
});

test("lets a proposal start through without a title", () => {
  assert.equal(sessionStartHook({ hook_event_name: "PreToolUse", tool_name: START_TOOL, tool_input: { proposal_id: "task_a3630d63" } }), null);
});

test("ignores other tools", () => {
  assert.equal(sessionStartHook({ hook_event_name: "PreToolUse", tool_name: "Bash", tool_input: { command: "ls" } }), null);
});

test("reminds a started session to detach when pinned", () => {
  const response = 'Started session "[修复] 菜单" (session_id: local_655ae19e-8782-4f2b-b96b-fe886b6ac475, name: x). It runs on its own';
  assert.equal(startedSession(response), "local_655ae19e-8782-4f2b-b96b-fe886b6ac475");
  assert.equal(startedSession([{ type: "text", text: response }]), "local_655ae19e-8782-4f2b-b96b-fe886b6ac475");
  const result = sessionStartHook({ hook_event_name: "PostToolUse", tool_name: START_TOOL, tool_input: {}, tool_response: response });
  assert.equal(result.context, afterStartNote("local_655ae19e-8782-4f2b-b96b-fe886b6ac475"));
  assert.match(result.context, /pinned/);
});

test("says nothing after a proposal card that started no session", () => {
  const response = 'Proposed "[修复] 菜单" (task_id: task_a3630d63). The user sees a card';
  assert.equal(sessionStartHook({ hook_event_name: "PostToolUse", tool_name: START_TOOL, tool_input: {}, tool_response: response }), null);
});
