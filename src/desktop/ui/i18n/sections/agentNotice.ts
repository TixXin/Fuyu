export type AgentNoticeText = {
  headline: {
    working: (tool: string | null) => string;
    needs: (tool: string) => string;
    question: string;
    yourTurn: string;
    done: string;
    failed: string;
  };
  state: Record<"working" | "needs" | "yourTurn" | "done" | "failed" | "question" | "plan", string>;
  islandOff: { hint: string; enable: string };
  agent: string;
  wants: (tool: string) => string;
  openPage: string;
  focusWindow: string;
  expandReading: string;
  restoreReading: string;
  recentTitle: string;
  recentCount: (count: number) => string;
  recentOpen: string;
  recentClear: string;
  recentMore: string;
  recentLess: string;
  count: (index: number, total: number) => string;
  you: (prompt: string) => string;
  model: (label: string) => string;
};

export const zhCN: AgentNoticeText = {
  headline: {
    working: (tool) => (tool ? `运行中 · ${tool}` : "运行中"),
    needs: (tool) => `等你确认 · ${tool}`,
    question: "等你回答",
    yourTurn: "等你回复",
    done: "这一轮完成了",
    failed: "出错了",
  },
  state: { working: "运行中", needs: "等你确认", yourTurn: "等你回复", done: "完成", failed: "出错", question: "等你回答", plan: "审阅计划" },
  islandOff: { hint: "岛上审批没打开，这次要回原窗口处理", enable: "以后在岛上处理" },
  agent: "AI Agent",
  wants: (tool) => `想运行 ${tool}：`,
  openPage: "打开 Agent 页",
  focusWindow: "切到会话所在的窗口",
  expandReading: "放大并固定阅读",
  restoreReading: "还原通知大小",
  recentTitle: "最近通知",
  recentCount: (count) => `${count} 条最近通知`,
  recentOpen: "展开回看这条通知",
  recentClear: "清空最近通知",
  recentMore: "展开全部最近通知",
  recentLess: "收起最近通知列表",
  count: (index, total) => `${index}/${total}`,
  you: (prompt) => `你：${prompt}`,
  model: (label) => `模型：${label}`,
};

export const en: AgentNoticeText = {
  headline: {
    working: (tool) => (tool ? `Running · ${tool}` : "Running"),
    needs: (tool) => `Approve ${tool}?`,
    question: "Question for you",
    yourTurn: "Waiting for you",
    done: "Turn finished",
    failed: "Failed",
  },
  state: { working: "Running", needs: "Approve?", yourTurn: "Your turn", done: "Done", failed: "Failed", question: "Question", plan: "Review plan" },
  islandOff: { hint: "Island approvals are off, so answer this one in its own window", enable: "Handle these on the island" },
  agent: "AI Agent",
  wants: (tool) => `Wants to run ${tool}:`,
  openPage: "Open the Agent page",
  focusWindow: "Switch to the session's window",
  expandReading: "Expand and pin to read",
  restoreReading: "Restore notice size",
  recentTitle: "Recent notice",
  recentCount: (count) => `${count} recent notices`,
  recentOpen: "Reopen this notice",
  recentClear: "Clear recent notices",
  recentMore: "Show all recent notices",
  recentLess: "Hide recent notice list",
  count: (index, total) => `${index}/${total}`,
  you: (prompt) => `You: ${prompt}`,
  model: (label) => `Model: ${label}`,
};
