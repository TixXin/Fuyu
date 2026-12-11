import type { ApprovalMode, ProblemCode, Verdict } from "./model.ts";

export interface Copy {
  title: string;
  hint: string;
  modeTitle: string;
  modes: Record<ApprovalMode, { label: string; hint: string }>;
  prefixes: string;
  prefixesHint: string;
  prefixesPlaceholder: string;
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
    hint: "钩子看不到 Antigravity 有没有开 TURBO，所以按你的用法选一档。浮屿没开、超时或出错时一律交给 Antigravity 自己处理，不会卡住会话。",
    modeTitle: "审批方式",
    modes: {
      turbo: { label: "不拦命令（开了 TURBO 选这个）", hint: "命令照 Antigravity 自己的设置跑，岛上不弹审批。Antigravity 向你提问时，浮屿主程序会在岛上显示「等你」（设置 → AI Agent 装好钩子即可）。" },
      strict: { label: "严格：在岛上审批会改东西的命令", hint: "下面放行的命令之外，Antigravity 每跑一条命令都先在岛上弹审批卡片，允许、拒绝或交回 Antigravity。" },
    },
    skipReadOnly: "只读命令不打扰",
    skipReadOnlyHint: "ls、cat、rg、git status / diff / log、gh … list / view、npm ls、docker ps 这类不改东西的命令直接交给 Antigravity。",
    followCliRules: "照 agy CLI 的权限设置",
    followCliRulesHint: "只对 agy CLI 的会话生效：CLI 设成 always-proceed，或命令命中 permissions 里的 allow / deny 时，不在岛上问。桌面 App 和 IDE 不读这份设置。",
    prefixes: "自己放行的命令开头",
    prefixesHint: "一行一个，例如 pnpm test。命令按 ;、&&、||、| 拆开后，每一段都命中只读命令或这里的开头才放行；带重定向的命令照样弹出。",
    prefixesPlaceholder: "例如：\npnpm test\nmake check",
    statusOn: "已在 Antigravity 里装好钩子，正在等命令。",
    statusOff: "不拦命令：Antigravity 里没有这个钩子。",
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
    hint: "Hooks can't see whether Antigravity's TURBO mode is on, so pick the mode that fits how you work. If Fuyu is off, times out or fails, Antigravity decides on its own, so sessions never get stuck.",
    modeTitle: "Approval mode",
    modes: {
      turbo: { label: "Don't stop commands (pick this with TURBO)", hint: "Commands run under Antigravity's own settings with no approval card. When Antigravity asks you a question, Fuyu itself shows it as waiting on the island (install the hooks in Settings → AI Agent)." },
      strict: { label: "Strict: approve commands that change things", hint: "Apart from the commands let through below, every command Antigravity runs first shows an approval card: allow, deny or hand it back to Antigravity." },
    },
    skipReadOnly: "Let read-only commands through",
    skipReadOnlyHint: "Commands that change nothing, like ls, cat, rg, git status / diff / log, gh … list / view, npm ls and docker ps, go straight to Antigravity.",
    followCliRules: "Follow the agy CLI permissions",
    followCliRulesHint: "agy CLI sessions only: when the CLI is set to always-proceed, or a command matches its allow or deny rules, the island doesn't ask. The desktop App and the IDE don't read these settings.",
    prefixes: "Your own allowed command starts",
    prefixesHint: "One per line, such as pnpm test. A command is split at ;, &&, || and |, and passes only when every part is read-only or starts with one of these; commands with redirects still ask.",
    prefixesPlaceholder: "pnpm test\nmake check",
    statusOn: "The hook is in Antigravity and waiting for commands.",
    statusOff: "Not stopping commands: Antigravity has no hook from this plugin.",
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
