import type { ProblemCode, Verdict } from "./model.ts";

export interface Copy {
  title: string;
  hint: string;
  enabled: string;
  skipReadOnly: string;
  skipReadOnlyHint: string;
  followCliRules: string;
  followCliRulesHint: string;
  statusOn: string;
  statusOff: string;
  problems: Record<ProblemCode, string>;
  limitsTitle: string;
  limits: string[];
  recentTitle: string;
  recentEmpty: string;
  verdicts: Record<Verdict, string>;
}

export const TEXT: Record<"zh-CN" | "en", Copy> = {
  "zh-CN": {
    title: "Antigravity 岛上审批（实验）",
    hint: "Antigravity 要跑命令时先在岛上弹审批卡片，允许、拒绝或交回 Antigravity 自己确认。浮屿没开、超时或出错时一律放行给 Antigravity 自己处理，不会卡住会话。",
    enabled: "在岛上审批 Antigravity 的命令",
    skipReadOnly: "只读命令不打扰",
    skipReadOnlyHint: "ls、cat、rg、git status / diff / log 这类不改东西的命令直接交给 Antigravity。",
    followCliRules: "照 agy CLI 的权限设置",
    followCliRulesHint: "CLI 设成 always-proceed，或命令命中 permissions 里的 allow / deny 时，不在岛上问。",
    statusOn: "已在 Antigravity 里装好钩子，正在等命令。",
    statusOff: "已关闭，Antigravity 里没有这个钩子。",
    problems: {
      "no-antigravity": "这台电脑上没找到 Antigravity（~/.gemini 不存在）。",
      "no-approvals": "浮屿的审批服务没开：到设置 → AI Agent 打开「在岛上审批」。",
      "start-failed": "没能启动本机转发，钩子没装上。",
    },
    limitsTitle: "已知限制",
    limits: [
      "Antigravity 不告诉钩子当前是不是 TURBO 模式，IDE 和 App 的自动执行设置读不到。",
      "岛上允许后，Antigravity 自己的策略仍可能再问一次。",
      "只拦 run_command，改文件等其他工具照旧由 Antigravity 处理。",
    ],
    recentTitle: "最近的命令",
    recentEmpty: "还没有经过这里的命令。",
    verdicts: { allow: "已允许", deny: "已拒绝", ask: "交回", skipped: "没打扰" },
  },
  en: {
    title: "Antigravity island approval (experimental)",
    hint: "Before Antigravity runs a command, a card on the island lets you allow, deny or hand it back to Antigravity. If Fuyu is off, times out or fails, Antigravity decides on its own, so sessions never get stuck.",
    enabled: "Approve Antigravity commands on the island",
    skipReadOnly: "Let read-only commands through",
    skipReadOnlyHint: "Commands that change nothing, like ls, cat, rg and git status / diff / log, go straight to Antigravity.",
    followCliRules: "Follow the agy CLI permissions",
    followCliRulesHint: "When the CLI is set to always-proceed, or a command matches its allow or deny rules, the island doesn't ask.",
    statusOn: "The hook is in Antigravity and waiting for commands.",
    statusOff: "Off: Antigravity has no hook from this plugin.",
    problems: {
      "no-antigravity": "Antigravity isn't on this computer (~/.gemini is missing).",
      "no-approvals": "Fuyu's approvals are off: turn on Approve on the island in Settings → AI Agent.",
      "start-failed": "The local relay didn't start, so the hook isn't installed.",
    },
    limitsTitle: "Known limits",
    limits: [
      "Antigravity doesn't tell hooks whether TURBO mode is on, and the IDE and App auto-run settings can't be read.",
      "After you allow on the island, Antigravity's own policy may still ask again.",
      "Only run_command is checked; file edits and other tools stay with Antigravity.",
    ],
    recentTitle: "Recent commands",
    recentEmpty: "No commands have come through yet.",
    verdicts: { allow: "Allowed", deny: "Denied", ask: "Handed back", skipped: "Let through" },
  },
};
