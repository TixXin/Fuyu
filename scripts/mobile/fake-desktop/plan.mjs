const MINUTE = 60_000;
const DESK = "mcp__ccd_turn__update_plan";
const text = (value) => ({ kind: "text", text: value });
const use = (callId, name, input) => ({ kind: "toolUse", callId, name, input: typeof input === "string" ? input : JSON.stringify(input) });
const result = (callId, name, output, isError = false) => ({ kind: "toolResult", callId, name, output, isError, truncated: false });

const DESK_STEPS = ["读现有解析器的代码", "设计新的词法分析", "写解析器", "补单元测试", "接入命令行", "跑回归测试", "更新文档"];
const FAR_STEPS = ["梳理旧接口", "写迁移脚本", "改调用方", "补兼容层", "跑全量测试", "收尾清理"];
const TODO_STEPS = [["读懂现有代码", "正在读现有代码"], ["改写核心逻辑", "正在改写核心逻辑"], ["补测试", "正在补测试"], ["更新说明", "正在更新说明"], ["自查一遍", "正在自查"]];
const NEW_STEPS = ["确认新需求", "改设置页", "补截图", "自测", "写说明"];

const PLAN_SESSIONS = {
  "s-plan-desk": { provider: "claudeCode", title: "桌面版清单：正在写解析器（第 3/7 步）", kind: "desktop", total: 7, step: 3, working: true },
  "s-plan-far": { provider: "claudeCode", title: "整份清单在更早的对话里（只知道第 4/6 步）", kind: "desktop", total: 6, step: 4, working: true },
  "s-plan-todo": { provider: "claudeCode", title: "TodoWrite 整份清单（第 2/5 步）", kind: "todowrite", total: 5, step: 2, working: true },
  "s-plan-done": { provider: "codex", title: "清单全部完成", kind: "codex", total: 3, step: 4, working: false },
  "s-plan-after": { provider: "codex", title: "清单完成后又发了新消息（不显示）", kind: "codex", total: 3, step: 4, working: false },
  "s-plan-long": { provider: "claudeCode", title: "三十步和奇怪的文字", kind: "long", total: 30, step: 12, working: true },
  "s-plan-none": { provider: "claudeCode", title: "没有清单的会话", kind: "none", total: 0, step: 0, working: false },
};

export const PLAN_SESSION_IDS = Object.keys(PLAN_SESSIONS);

export function planSessions(now) {
  return Object.entries(PLAN_SESSIONS).map(([sessionId, spec], index) => ({
    key: `${spec.provider}:${sessionId}`,
    provider: spec.provider,
    sessionId,
    title: spec.title,
    cwd: "/Users/demo/fuyu",
    phase: spec.working ? "working" : "idle",
    light: spec.working ? "working" : "done",
    updatedAt: now - (index + 1) * 20_000,
    remoteHost: null,
    listed: true,
    unseen: false,
    ...(spec.working ? { turnStartedAt: now - 5 * MINUTE } : {}),
  }));
}

function deskItems(steps, step) {
  return steps.map((content, index) => ({ content, status: index + 1 < step ? "completed" : index + 1 === step ? "in_progress" : "pending" }));
}

function todoItems(step) {
  return TODO_STEPS.map(([content, activeForm], index) => ({ content, activeForm, status: index + 1 < step ? "completed" : index + 1 === step ? "in_progress" : "pending" }));
}

function longItems(step) {
  const odd = ["含零宽字符\u200b的一步", "含方向覆盖\u202e字符的一步", "表情 😀🚀 的一步", `超长${"很长的一步".repeat(60)}`, "有\n换行\t和制表符的一步"];
  return Array.from({ length: 30 }, (_, index) => ({ content: index < odd.length ? odd[index] : `第 ${index + 1} 步：处理第 ${index + 1} 个模块`, status: index + 1 < step ? "completed" : index + 1 === step ? "in_progress" : "pending" }));
}

function progressText(step, total) {
  return step > total ? "Plan updated: every step is done." : `Plan updated: step ${step} of ${total} is in progress.`;
}

function rowsOf(sessionId, now) {
  const spec = PLAN_SESSIONS[sessionId];
  const user = (value) => ["user", [text(value)]];
  const assistant = (...blocks) => ["assistant", blocks];
  if (spec.kind === "desktop" && sessionId === "s-plan-desk") {
    return [
      user("把解析器重构一下"),
      assistant(text("好，我先列个计划。"), use("p1", DESK, { scope: "first_task", intro: "分七步重构解析器", items: deskItems(DESK_STEPS, 1) })),
      ["user", [result("p1", DESK, "Plan shown (7 steps).")]],
      assistant(use("p2", DESK, { done: [1, 2], start: 3 })),
      ["user", [result("p2", DESK, "Plan updated: step 3 of 7 is in progress.")]],
      assistant(use("p3", "Bash", { command: "cargo test parser" })),
    ];
  }
  if (sessionId === "s-plan-far") {
    const rows = [user("把旧接口迁到新版"), assistant(text("先列计划。"), use("f1", DESK, { scope: "first_task", items: deskItems(FAR_STEPS, 1) })), ["user", [result("f1", DESK, "Plan shown (6 steps).")]]];
    for (let index = 0; index < 90; index += 1) rows.push(user(`继续：第 ${index + 1} 个文件`), assistant(text(`第 ${index + 1} 个文件处理完了。`)));
    rows.push(assistant(use("f2", DESK, { advance: true })), ["user", [result("f2", DESK, "Plan updated: step 2 of 6 is in progress.")]]);
    rows.push(assistant(use("f3", DESK, { done: [2, 3], start: 4 })), ["user", [result("f3", DESK, "Plan updated: step 4 of 6 is in progress.")]]);
    rows.push(assistant(use("f4", "Bash", { command: "pnpm test" })));
    return rows;
  }
  if (spec.kind === "todowrite") {
    return [
      user("做完这一批改动"),
      assistant(text("我先写下待办。"), use("t1", "TodoWrite", { todos: todoItems(1) })),
      ["user", [result("t1", "TodoWrite", "ok")]],
      assistant(use("t2", "TodoWrite", { todos: todoItems(2) })),
      ["user", [result("t2", "TodoWrite", "ok")]],
      assistant(use("t3", "Bash", { command: "pnpm test:changed" })),
    ];
  }
  if (spec.kind === "codex") {
    const plan = (step) => JSON.stringify({ explanation: "按顺序做", plan: ["写代码", "跑测试", "写说明"].map((content, index) => ({ step: content, status: index + 1 < step ? "completed" : index + 1 === step ? "in_progress" : "pending" })) });
    const rows = [user("加一个导出按钮"), assistant(use("c1", "update_plan", plan(1))), ["user", [result("c1", "update_plan", "Plan updated")]], assistant(use("c2", "update_plan", plan(4))), ["user", [result("c2", "update_plan", "Plan updated")]], assistant(text("三步都做完了。"))];
    if (sessionId === "s-plan-after") rows.push(user("再加一个暗色模式"), assistant(text("好，我看一下现有的主题。")));
    return rows;
  }
  if (spec.kind === "long") {
    return [user("把三十个模块都过一遍"), assistant(use("l1", DESK, { scope: "first_task", items: longItems(12) })), ["user", [result("l1", DESK, "Plan shown (30 steps).")]], assistant(use("l2", "Bash", { command: "pnpm lint" }))];
  }
  return [user("你好"), assistant(text("你好，有什么要做的？"))];
}

export function planTranscript(sessionId, now) {
  if (!PLAN_SESSIONS[sessionId]) return null;
  return rowsOf(sessionId, now).map(([role, blocks], index, all) => ({ id: `pl-${sessionId}-${index + 1}`, seq: index + 1, role, blocks, model: role === "assistant" ? "claude-sonnet-5-5" : undefined, timestamp: now - (all.length - index) * 20_000 }));
}

export const PLAN_ACTIONS = ["advance", "done", "new"];

export function runPlan({ state, events, append, sessionId = "s-plan-desk", action = "advance" }) {
  const spec = PLAN_SESSIONS[sessionId];
  if (!spec || !["desktop", "todowrite", "long"].includes(spec.kind)) return `这条会话不能推进清单，可用：s-plan-desk | s-plan-far | s-plan-todo | s-plan-long`;
  if (!PLAN_ACTIONS.includes(action)) return `没有这个动作：${action}（${PLAN_ACTIONS.join(" | ")}）`;
  const progress = (state.planProgress ??= new Map());
  const now = progress.get(sessionId) ?? { step: spec.step, total: spec.total };
  const callId = `plan-${Date.now()}`;
  let input;
  let output;
  let name = spec.kind === "todowrite" ? "TodoWrite" : DESK;
  if (action === "new") {
    now.step = 1;
    now.total = NEW_STEPS.length;
    input = spec.kind === "todowrite" ? { todos: NEW_STEPS.map((content, index) => ({ content, activeForm: `正在${content}`, status: index === 0 ? "in_progress" : "pending" })) } : { scope: "new_task", items: deskItems(NEW_STEPS, 1) };
    output = spec.kind === "todowrite" ? "ok" : `Plan shown (${NEW_STEPS.length} steps).`;
  } else {
    const before = now.step;
    now.step = Math.min(now.total + 1, before + 1);
    if (spec.kind === "todowrite") {
      input = { todos: now.step > now.total ? todoItems(99) : todoItems(now.step) };
      output = "ok";
    } else {
      input = action === "advance" ? { advance: true } : { done: [before], ...(now.step <= now.total ? { start: now.step } : {}) };
      output = progressText(now.step, now.total);
    }
  }
  progress.set(sessionId, now);
  events.appended(sessionId, append(sessionId, "assistant", [use(callId, name, input)]));
  setTimeout(() => events.appended(sessionId, append(sessionId, "user", [result(callId, name, output)])), 700);
  return `${sessionId}：${action} → ${now.step > now.total ? "全部完成" : `第 ${now.step}/${now.total} 步`}`;
}
