import type { SlashCommandItem } from "../slashCommands.ts";

const DEMO_CLAUDE_COMMANDS: readonly SlashCommandItem[] = [
  { name: "/test-changed", description: "运行当前改动相关的单元测试与检查", source: "project" },
  { name: "/review-pr", description: "审查当前分支的改动并列出风险", source: "project" },
  { name: "/handoff", description: "整理当前任务交接记录", source: "user" },
  {
    name: "/compact",
    description: "Compress conversation history to free context",
    descriptions: { "zh-CN": "压缩对话历史，腾出上下文空间", en: "Compress conversation history to free context" },
    source: "builtin",
  },
  {
    name: "/clear",
    description: "Clear conversation history and start fresh",
    descriptions: { "zh-CN": "清空当前对话记录，重新开始", en: "Clear conversation history and start fresh" },
    source: "builtin",
  },
  {
    name: "/review",
    description: "Review recent code changes",
    descriptions: { "zh-CN": "审查最近的代码改动", en: "Review recent code changes" },
    source: "builtin",
  },
  {
    name: "/plan",
    description: "Switch to plan mode before making changes",
    descriptions: { "zh-CN": "进入计划模式，先出方案再动手", en: "Switch to plan mode before making changes" },
    source: "builtin",
  },
  {
    name: "/cost",
    description: "Show token usage and cost for this session",
    descriptions: { "zh-CN": "查看本次会话的用量和费用", en: "Show token usage and cost for this session" },
    source: "builtin",
  },
  {
    name: "/diff",
    description: "Inspect uncommitted changes",
    descriptions: { "zh-CN": "查看当前未提交的代码改动", en: "Inspect uncommitted changes" },
    source: "builtin",
  },
  {
    name: "/help",
    description: "Show available commands and help",
    descriptions: { "zh-CN": "查看可用命令和使用说明", en: "Show available commands and help" },
    source: "builtin",
  },
];

export function demoSlashCommandsFor(params: Record<string, unknown>) {
  const provider = typeof params.provider === "string" ? params.provider : "";
  const sessionId = typeof params.sessionId === "string" ? params.sessionId : "";
  if (provider !== "claudeCode" && provider !== "claude") {
    return { provider, sessionId, commands: [] };
  }
  return {
    provider,
    sessionId,
    commands: DEMO_CLAUDE_COMMANDS.map((item) => ({
      ...item,
      ...(item.descriptions ? { descriptions: { ...item.descriptions } } : {}),
    })),
  };
}
