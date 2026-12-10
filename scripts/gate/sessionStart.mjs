#!/usr/bin/env node
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";

export const START_TOOL = "mcp__ccd_session__start_session";
export const CATEGORIES = ["总管", "推手", "问答", "任务", "修复", "开发", "设计", "调研", "文档", "发版", "插件", "浮汐", "杂项"];
const ID = String.raw`[A-Z]\d+(?:\.\d+)*|#\d+`;
const PREFIX = new RegExp(String.raw`^(?:\[(?:${CATEGORIES.join("|")}|${ID})\]|${ID}) +\S`);
const CHINESE = /[㐀-鿿]/;

export function titleProblem(title) {
  const text = String(title ?? "").trim();
  if (PREFIX.test(text) && CHINESE.test(text.replace(PREFIX, ""))) return null;
  return `会话标题「${text}」不合规矩：title 要写成「编号 中文主题」（如「C258 展开面板首页策略」「E113.6 手机远控 App」）或「[分类] 中文主题」（如「[修复] 回归页菜单焦点偶发失败」），分类只能用 ${CATEGORIES.map((name) => `[${name}]`).join(" ")}。侧栏显示的就是这个标题，自动命名改不掉它。改好 title 再开（根 AGENTS.md「开子会话」）。`;
}

export function startedSession(response) {
  const text = typeof response === "string" ? response : JSON.stringify(response ?? "");
  return /session_id: (local_[\w-]+)/.exec(text)?.[1] ?? null;
}

export function afterStartNote(id) {
  return `已开会话 ${id}。按根 AGENTS.md「开子会话」：本会话在侧栏置顶时（mcp__ccd_session_mgmt__get_session self 的 pinned 为 true），现在就对 ${id} 调 mcp__ccd_session_mgmt__detach_session 移到顶层；没置顶就让它照常挂着，不用动。`;
}

export function sessionStartHook(input) {
  if (input?.tool_name !== START_TOOL) return null;
  const args = input.tool_input ?? {};
  if (input.hook_event_name === "PostToolUse") {
    const id = startedSession(input.tool_response);
    return id ? { context: afterStartNote(id) } : null;
  }
  if (args.proposal_id && !args.title) return null;
  const problem = titleProblem(args.title);
  return problem ? { deny: problem } : null;
}

export function main() {
  if (process.env.FUYU_GATE === "off") return;
  let input;
  try {
    input = JSON.parse(readFileSync(0, "utf8"));
  } catch {
    return;
  }
  const result = sessionStartHook(input);
  if (result?.deny) {
    process.stderr.write(`${result.deny}\n`);
    process.exitCode = 2;
  } else if (result?.context) {
    process.stdout.write(`${JSON.stringify({ hookSpecificOutput: { hookEventName: "PostToolUse", additionalContext: result.context } })}\n`);
  }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) main();
