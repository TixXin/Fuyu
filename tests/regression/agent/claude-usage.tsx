import { act, StrictMode, type CSSProperties } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/windows/island/IslandApp";
import { IslandShell } from "../../../src/desktop/ui/windows/island/IslandShell";
import { useLatestMessagePreview } from "../../../src/desktop/ui/features/messages/island/useLatestMessagePreview";
import type { PluginNotificationsController } from "../../../src/desktop/ui/features/messages/island/usePluginNotifications";

const NO_PLUGIN_NOTIFICATIONS: PluginNotificationsController = { notification: null, dismiss: () => {}, runAction: () => {}, post: () => {} };
import { ClaudeUsageGauge } from "../../../src/desktop/ui/features/claude-usage/ClaudeUsageGauge";
import { CompactUsageBar } from "../../../src/desktop/ui/features/claude-usage/CompactUsageBar";
import { COMPACT_USAGE_BAR_WIDTH, pickCompactUsageBar } from "../../../src/desktop/ui/features/claude-usage/compactBar";
import { HoverOnlyUsageGauge } from "../../../src/desktop/ui/features/claude-usage/HoverOnlyUsageGauge";
import type { HoverUsage } from "../../../src/desktop/ui/features/claude-usage/api";
import { isPlan, PlanKeyField } from "../../../src/desktop/ui/features/claude-usage/PlanKeyFields";
import "../../../src/desktop/ui/features/agent-status/plugin/services.ts";
import "../../../src/desktop/ui/windows/settings/LayoutEditor.css";
import type { AgentUsage } from "../../../src/desktop/ui/features/agent-status/api";
import { CLAUDE_USAGE_GAUGE_WIDTH, HOVER_USAGE_PROVIDERS, USAGE_COLORS, USAGE_PROVIDERS } from "../../../src/desktop/ui/features/claude-usage/usageRing";
import { useQQNotifications } from "../../../src/desktop/ui/features/messages/qq-notifications/QQNotifications";
import { useWeChatReminders } from "../../../src/desktop/ui/features/messages/wechat/WeChatReminders";
import { useMail } from "../../../src/desktop/ui/features/messages/mail/MailPanel";
import { useFixtureLines } from "../shared/islandLines";
import { animationsDone, until } from "../shared/pollUntil";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
const automated = new URLSearchParams(location.search).has("test");
const keys = ["fuyu-qq-notifications-enabled", "fuyu-wechat-reminders-enabled", "fuyu-qq-mail-settings"];
const originals = keys.map((key) => localStorage.getItem(key));
keys.forEach((key) => localStorage.removeItem(key));
window.addEventListener("beforeunload", () => {
  keys.forEach((key, index) => originals[index] === null ? localStorage.removeItem(key) : localStorage.setItem(key, originals[index]!));
});

const MINUTE = 60_000;
const now = Date.now();
Date.now = () => now;
const USAGE_POLL_MS = 30_000;
const startInterval = window.setInterval.bind(window);
window.setInterval = ((handler: TimerHandler, ms?: number) => (ms ?? 0) >= USAGE_POLL_MS ? 0 : startInterval(handler, ms)) as typeof window.setInterval;
const at = (minutes: number) => Date.now() + minutes * MINUTE;
const snapshot = (overrides: Partial<AgentUsage> = {}): AgentUsage => ({
  updatedAt: Date.now() - 2 * MINUTE,
  fiveHour: { name: "", used: 42, resetsAt: at(132.5) },
  sevenDay: { name: "", used: 76, resetsAt: at(3 * 1440 + 4 * 60 - 0.5) },
  models: [],
  plan: null,
  ...overrides,
});
let current: AgentUsage | null = snapshot();
const others: Record<string, AgentUsage> = {
  codex: snapshot({ source: "codex", plan: "Plus", fiveHour: { name: "", used: 18, resetsAt: at(200) }, sevenDay: { name: "", used: 40, resetsAt: at(5000) } }),
  antigravity: snapshot({
    source: "antigravity",
    plan: "Pro",
    fiveHour: { name: "gemini5h", used: 8, resetsAt: at(294) },
    sevenDay: { name: "gemini7d", used: 2, resetsAt: at(6 * 1440) },
    models: [{ name: "3p5h", used: 15, resetsAt: at(300) }],
  }),
  glm: snapshot({ source: "glm", plan: "GLM Coding Pro", fiveHour: { name: "", used: 35, resetsAt: at(90.5) }, sevenDay: { name: "", used: 52, resetsAt: at(2 * 1440 + 18 * 60 - 0.5) }, models: [{ name: "mcpMonth", used: 8, resetsAt: null }] }),
  kimi: snapshot({ source: "kimi", fiveHour: { name: "", used: 60, resetsAt: at(45) }, sevenDay: null, models: [{ name: "month", used: 30, resetsAt: at(20000) }] }),
  cursor: snapshot({ source: "cursor", plan: "Pro", fiveHour: null, sevenDay: null, models: [{ name: "month", used: 64, resetsAt: at(9 * 1440 - 0.5) }, { name: "cursorAuto", used: 20, resetsAt: null }] }),
};
const hoverData: Record<string, HoverUsage> = {
  workbuddy: {
    provider: "workbuddy",
    updatedAt: Date.now() - 2 * MINUTE,
    source: "workbuddy",
    editions: ["cn"],
    available: null,
    credits: { today: 12.5, sevenDay: 40, total: 88, totalTokens: 20_000, sessions: 3 },
    wallets: [],
    error: null,
  },
  dsh: {
    provider: "dsh",
    updatedAt: Date.now() - 2 * MINUTE,
    source: "dshApi",
    available: true,
    credits: null,
    wallets: [{ currency: "CNY", total: "63.88", toppedUp: "63.88", granted: "0.00" }],
    error: null,
  },
};
let reads = 0;
let refreshes = 0;
const planReads: string[] = [];
const antigravityReads: boolean[] = [];
const cursorReads: boolean[] = [];
const hoverReads: string[] = [];
const balanceAsks: boolean[] = [];
const keyWrites: string[] = [];
const savedKeys = new Map<string, string | null>();
mockIPC((command, payload) => {
  if (command === "get_plan_key") {
    const { provider } = payload as { provider: string };
    return { saved: savedKeys.has(provider), platform: savedKeys.get(provider) ?? null };
  }
  if (command === "has_plan_config_key") return (payload as { provider: string }).provider === "kimi";
  if (command === "set_plan_key") {
    const { provider, key, platform } = payload as { provider: string; key: string; platform: string | null };
    keyWrites.push(`${provider}:${key}:${platform ?? ""}`);
    if (key.trim() || (platform && savedKeys.has(provider))) savedKeys.set(provider, platform);
    else savedKeys.delete(provider);
    return savedKeys.has(provider);
  }
  if (command === "get_codex_usage") return others.codex;
  if (command === "get_antigravity_usage") {
    const { refresh } = payload as { refresh: boolean };
    antigravityReads.push(refresh);
    return others.antigravity;
  }
  if (command === "get_cursor_usage") {
    cursorReads.push((payload as { refresh: boolean }).refresh);
    return others.cursor;
  }
  if (command === "get_hover_usage") {
    const { provider, refresh } = payload as { provider: string; refresh: boolean };
    hoverReads.push(`${provider}:${refresh}`);
    return hoverData[provider];
  }
  if (command === "get_workbuddy_balance") {
    balanceAsks.push((payload as { refresh: boolean }).refresh);
    hoverData.workbuddy = { ...hoverData.workbuddy, balance: { state: "ready", remaining: 321, total: 500, used: 179, unlimited: false, parts: null, plan: null, updatedAt: Date.now() } };
    return hoverData.workbuddy.balance;
  }
  if (command === "get_plan_usage") {
    const { provider, refresh } = payload as { provider: string; refresh: boolean };
    planReads.push(`${provider}:${refresh}`);
    if (savedKeys.get(provider) === "zai") return { ...others[provider], error: { kind: "loginRequired", message: "401" } };
    return others[provider];
  }
  if (command === "refresh_claude_usage") {
    refreshes += 1;
    return;
  }
  if (command === "get_qq_mail_state") return [{
    revision: 0, email: "", configured: false, enabled: false, syncing: false,
    status: "disabled", unreadCount: 0, items: [], lastSyncedAt: null, error: null,
  }];
  if (command === "get_agent_usage") {
    reads += 1;
    return current;
  }
}, { shouldMockEvents: true });

let compactBarClicks = 0;

function Fixture({ all = false, hoverOnly = false, compactBar = false }: { all?: boolean; hoverOnly?: boolean; compactBar?: boolean }) {
  const qq = useQQNotifications(true);
  const wechat = useWeChatReminders(true);
  const qqMail = useMail(true);
  const preview = useLatestMessagePreview(qq, wechat, qqMail, NO_PLUGIN_NOTIFICATIONS);
  const providers = all ? USAGE_PROVIDERS : USAGE_PROVIDERS.slice(0, 1);
  const compactReading = compactBar
    ? pickCompactUsageBar([{ provider: USAGE_PROVIDERS[0], usage: snapshot({ fiveHour: { name: "", used: 82, resetsAt: at(45) } }) }], Date.now(), { mode: "high", threshold: 75 })
    : null;
  const gauges = compactBar && compactReading
    ? [{ id: "usage:compact-bar", node: <CompactUsageBar reading={compactReading} now={Date.now()} onRefresh={() => { compactBarClicks += 1; }} /> }]
    : hoverOnly
      ? [{ id: "usage:hover", node: <HoverOnlyUsageGauge providers={HOVER_USAGE_PROVIDERS} /> }]
      : providers.map((provider) => ({ id: `usage:${provider.id}`, node: <ClaudeUsageGauge key={provider.id} provider={provider} /> }));
  const sideWidth = compactBar ? COMPACT_USAGE_BAR_WIDTH : gauges.length * CLAUDE_USAGE_GAUGE_WIDTH;
  useFixtureLines({ messages: { qq: qq, wechat: wechat, mail: qqMail, plugin: NO_PLUGIN_NOTIFICATIONS, preview: preview }, agents: null, status: { state: "idle", label: "AI Agent 空闲或已完成" }, todoTitle: "剩余3个待办" });
  const cls = compactBar ? "stage stage--compact-bar" : hoverOnly ? "stage stage--hover-only" : `stage${all ? " stage--all" : ""}`;
  return <div className={cls} style={{ "--collapsed-island-width": `${280 + sideWidth}px` } as CSSProperties}>
    <IslandShell
      mode="collapsed" page="todo" isTucked={false} isDetached={true} showTitle={false}
      showCollapsedText={true} appearanceMode="classic" nativeGlassState="disabled"
      features={{ todo: true, music: false, clipboard: true, shelf: true, qq: false, wechat: false, qqMail: false, agents: false, translation: false, calendar: false, screenshots: false, timer: false }}
      collapsedSlots={{ gauges, sideWidth }}
      onOpenPage={() => {}}
      onPageChange={() => {}} onWindowDragStart={() => {}} onCollapse={() => {}}
      onResetPosition={() => {}} minimizesToTray onMinimize={() => {}} onOpenSettings={() => {}} onOpenTranslator={() => {}} onTuck={() => {}} onReveal={() => {}} pageDigitModifiers="Alt" hoverSwitchPage={false} hoverSwitchDelayMs={0}>
      <span>待办清单</span>
    </IslandShell>
  </div>;
}

const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}
const button = () => document.querySelector<HTMLButtonElement>(".island__gauge-slot .claude-usage-gauge")!;
const anchor = () => button().parentElement!;
const card = () => document.querySelector<HTMLElement>(".island-hover-card");
const cardLines = () => [...card()!.querySelectorAll(".island-hover-card__line")].map((line) => line.textContent);
const arcColors = () => [...button().querySelectorAll(".mini-ring__arc")].map((arc) => (arc as SVGElement).style.stroke);
const CARD_DELAY_MS = 200;
const shownCard = () => until(() => card() && animationsDone(card()!) && card());
const push = async (next: AgentUsage | null) => {
  const shown = button().getAttribute("aria-label");
  current = next;
  await act(async () => button().click());
  await until(() => button().getAttribute("aria-label") !== shown);
};
const hover = async () => {
  await act(async () => { anchor().dispatchEvent(new PointerEvent("pointerover", { bubbles: true })); });
  await shownCard();
};
const leave = () => act(async () => { anchor().dispatchEvent(new PointerEvent("pointerout", { bubbles: true, relatedTarget: document.body })); });
const results = document.getElementById("results")!;

async function runChecks() {
  try {
    await until(() => button()?.querySelectorAll(".mini-ring__arc").length === 2);
    check(button() && button().nextElementSibling === null && anchor().parentElement?.classList.contains("island__gauge-slot"), "用量环在仪表槽位里，是一个按钮");
    check(!button().title && !button().querySelector("[title]"), "不用原生 title 提示");
    check(button().querySelectorAll(".mini-ring__track").length === 2, "同心双环：两条底轨");
    check(arcColors().join() === [USAGE_COLORS.normal, USAGE_COLORS.warn].join(), "外环 42% 常态色，内环 76% 用 ≥70% 的颜色");
    const arc = button().querySelector(".mini-ring__arc")!;
    const track = button().querySelector(".mini-ring__track")!;
    (arc as SVGElement).style.transition = "none";
    const dark = [getComputedStyle(arc).stroke, getComputedStyle(track).stroke];
    document.body.classList.add("island-light");
    document.body.style.setProperty("--island-ink-rgb", "24, 24, 30");
    const light = [getComputedStyle(arc).stroke, getComputedStyle(track).stroke];
    document.body.classList.remove("island-light");
    document.body.style.removeProperty("--island-ink-rgb");
    (arc as SVGElement).style.transition = "";
    check(dark.join("|") === "rgb(255, 178, 122)|rgba(241, 240, 246, 0.12)" && light.join("|") === "rgb(147, 64, 15)|rgba(24, 24, 30, 0.12)",
      `深色岛和浅色岛各用一套颜色，轨道跟着岛的深浅（${dark.join(" / ")}；${light.join(" / ")}）`);

    const hoveredAt = performance.now();
    await act(async () => { anchor().dispatchEvent(new PointerEvent("pointerover", { bubbles: true })); });
    await until(card);
    const shownAfter = performance.now() - hoveredAt;
    check(card() && shownAfter >= CARD_DELAY_MS - 20, `停留不到 200ms 不出现卡片（${Math.round(shownAfter)}ms 后出现）`);
    await shownCard();
    const island = document.querySelector(".island")!.getBoundingClientRect();
    const box = card()!.getBoundingClientRect();
    check(card()!.closest(".stage") && !card()!.closest(".island"), "卡片画在舞台里、岛外面");
    check(box.top >= island.bottom && Math.abs(box.left + box.width / 2 - (island.left + island.width / 2)) < 1.5, "卡片在胶囊正下方居中");
    check(getComputedStyle(card()!).pointerEvents === "none", "卡片不接收鼠标");
    const lines = cardLines();
    check(lines[0] === "Claude Code" && lines[1] === "7 天 · 3 天 4 小时后重置76%" && lines[2] === "5 小时 · 2 小时 13 分后重置42%" && lines[3] === "2 分钟前更新 · 来自 claude-hud", `卡片内容：${lines.join(" / ")}`);
    await leave();
    check(!card(), "移开后卡片消失");

    const ring = button().getBoundingClientRect();
    const pointerX = ring.left + ring.width / 2;
    await act(async () => { anchor().dispatchEvent(new PointerEvent("pointerover", { bubbles: true, clientX: pointerX, clientY: ring.top + ring.height / 2 })); });
    await shownCard();
    const placed = card()!.getBoundingClientRect();
    check(placed.right <= pointerX - 8 || placed.left >= pointerX + 22, `鼠标停在环上时，卡片避开指针（卡片 ${Math.round(placed.left)}–${Math.round(placed.right)}，指针 ${Math.round(pointerX)}）`);
    check(placed.top >= document.querySelector(".island")!.getBoundingClientRect().bottom, "避开指针时卡片仍在胶囊下方");
    await leave();

    await push(snapshot({ source: "api", error: { kind: "loginRequired", message: "HTTP 401" } }));
    check(arcColors().join() === [USAGE_COLORS.normal, USAGE_COLORS.warn].join(), "直接查询失败但数据仍新鲜时，环不变灰");
    await hover();
    const failedLines = cardLines();
    check(failedLines[3] === "需要在 Claude Code 里重新登录" && failedLines[4] === "2 分钟前更新 · 来自 Anthropic", `卡片写出失败原因和来源：${failedLines.join(" / ")}`);
    await leave();

    await push(snapshot({ updatedAt: Date.now() - 20 * MINUTE }));
    check(arcColors().every((color) => color === USAGE_COLORS.stale), "超过 15 分钟的数据整体变灰");
    await push(null);
    check(button().querySelectorAll(".mini-ring__arc").length === 0 && button().querySelectorAll(".mini-ring__track").length === 2, "没有 claude-hud 快照时只显示灰色底轨");
    await hover();
    check(cardLines().join("|") === "Claude Code|暂无 Claude 用量（需要本机的 magpie 网关、claude-hud 的用量快照，或在设置 → AI Agent 的用量环里打开「直接向 Anthropic 查询」）", "卡片说明数据从哪来");
    await leave();

    const before = { reads, refreshes };
    await act(async () => button().click());
    check(await until(() => refreshes === before.refreshes + 1 && reads === before.reads + 1), "点击环先请求刷新，再重新读取用量");
    await act(async () => button().focus({ focusVisible: true } as FocusOptions));
    if (button().matches(":focus-visible")) check(card(), "键盘聚焦时也显示卡片");
    await act(async () => button().blur());
    check(!card(), "失去焦点后卡片消失");

    const all = [...document.querySelectorAll<HTMLButtonElement>(".stage--all .claude-usage-gauge")];
    check(all.map((gauge) => gauge.dataset.provider).join() === "claudeCode,codex,antigravity,glm,kimi,cursor", "六个环按 Claude Code、Codex、Antigravity、GLM、Kimi、Cursor 排列");
    const colorsOf = (gauge: HTMLElement) => [...gauge.querySelectorAll(".mini-ring__arc")].map((arc) => (arc as SVGElement).style.stroke);
    await until(() => all.slice(1).every((gauge) => colorsOf(gauge).length > 0));
    check(USAGE_PROVIDERS.slice(1).every((provider, index) => colorsOf(all[index + 1]).every((color) => color === provider.color)), "Codex、Antigravity、GLM、Kimi、Cursor 各用自己的颜色");
    const allIsland = document.querySelector(".stage--all .island")!.getBoundingClientRect();
    const boxes = all.map((gauge) => gauge.getBoundingClientRect());
    check(boxes.every((box) => box.width === 24 && box.height === 24), "用量环 24px，和会话环的分段环一样大");
    check(boxes.every((box, index) => box.right <= allIsland.right && (index === 0 || box.left >= boxes[index - 1].right)), "六个环都在胶囊里，互不重叠");
    check(antigravityReads.includes(false) && planReads.includes("glm:false") && planReads.includes("kimi:false") && cursorReads.includes(false), "Antigravity、GLM、Kimi 和 Cursor 的环按各自接口读用量");

    const cursorAnchor = all[5].parentElement!;
    await act(async () => { cursorAnchor.dispatchEvent(new PointerEvent("pointerover", { bubbles: true })); });
    await shownCard();
    check(cardLines().join(" / ").startsWith("Cursor · Pro / 本月 · 9 天 0 小时后重置64% / Auto 本月20%"), `Cursor 卡片：${cardLines().join(" / ")}`);
    await act(async () => { cursorAnchor.dispatchEvent(new PointerEvent("pointerout", { bubbles: true, relatedTarget: document.body })); });

    const agyAnchor = all[2].parentElement!;
    await act(async () => { agyAnchor.dispatchEvent(new PointerEvent("pointerover", { bubbles: true })); });
    await shownCard();
    check(cardLines().join(" / ").includes("Antigravity · Pro / Gemini / 7 天 · 6 天 0 小时后重置2% / 5 小时") && /Claude \/ GPT \/ 5 小时 · [^/]+后重置15%/.test(cardLines().join(" / ")), `Antigravity 卡片：${cardLines().join(" / ")}`);
    await act(async () => { agyAnchor.dispatchEvent(new PointerEvent("pointerout", { bubbles: true, relatedTarget: document.body })); });

    await act(async () => all[3].click());
    check(await until(() => planReads.includes("glm:true")), "点击 GLM 的环会重新向 GLM 查询");
    const glmAnchor = all[3].parentElement!;
    await act(async () => { glmAnchor.dispatchEvent(new PointerEvent("pointerover", { bubbles: true })); });
    await shownCard();
    check(cardLines().join(" / ") === "GLM · GLM Coding Pro / 7 天 · 2 天 18 小时后重置52% / 5 小时 · 1 小时 31 分后重置35% / MCP 本月8% / 2 分钟前更新 · 来自智谱开放平台", `GLM 卡片：${cardLines().join(" / ")}`);
    await act(async () => { glmAnchor.dispatchEvent(new PointerEvent("pointerout", { bubbles: true, relatedTarget: document.body })); });

    const hoverBtn = document.querySelector<HTMLButtonElement>(".stage--hover-only .claude-usage-gauge")!;
    await until(() => hoverReads.includes("workbuddy:false") && hoverReads.includes("dsh:false"));
    check(hoverBtn.dataset.provider === "hover" && hoverBtn.querySelectorAll(".mini-ring__arc").length === 0, "WorkBuddy 和 DSH 不画百分比圆环");
    const hoverAnchor = hoverBtn.parentElement!;
    check(balanceAsks.length === 0, "收起条没被指着时，不去问 WorkBuddy 的可用积分");
    await act(async () => { hoverAnchor.dispatchEvent(new PointerEvent("pointerover", { bubbles: true })); });
    await shownCard();
    await until(() => cardLines().some((line) => line?.includes("可用积分321")));
    check(balanceAsks.join() === "false" && cardLines().includes("通过本机的 WorkBuddy 读取，可在设置里关掉"), `指着用量环时才问一次，并写明怎么读到的：${cardLines().join(" / ")}`);
    const hoverCardText = cardLines().join(" / ");
    check(hoverCardText.includes("WorkBuddy / 已用积分 / ") && hoverCardText.includes("今日12.5") && hoverCardText.includes("DeepSeek Harness / 余额¥63.88"), `悬停卡片显示 WorkBuddy 积分和 DSH 余额：${hoverCardText}`);
    await act(async () => { hoverAnchor.dispatchEvent(new PointerEvent("pointerout", { bubbles: true, relatedTarget: document.body })); });

    const compactBtn = document.querySelector<HTMLButtonElement>(".stage--compact-bar .compact-usage-bar")!;
    const compactIsland = document.querySelector(".stage--compact-bar .island")!.getBoundingClientRect();
    const compactBox = compactBtn.getBoundingClientRect();
    check(compactBtn.dataset.level === "warn" && compactBtn.textContent === "82%" && compactBox.width <= COMPACT_USAGE_BAR_WIDTH && compactBox.right <= compactIsland.right,
      `紧凑额度微条高水位变色且不超出窄收起条（宽 ${Math.round(compactBox.width)}px）`);
    await act(async () => { compactBtn.click(); });
    check(compactBarClicks === 1, "点击紧凑额度微条触发刷新");
    const compactAnchor = compactBtn.parentElement!;
    await act(async () => { compactAnchor.dispatchEvent(new PointerEvent("pointerover", { bubbles: true })); });
    await shownCard();
    check(cardLines()[0] === "Claude Code" && cardLines()[2]?.includes("82%"), `紧凑额度微条悬停显示完整详情：${cardLines().join(" / ")}`);
    await act(async () => { compactAnchor.dispatchEvent(new PointerEvent("pointerout", { bubbles: true, relatedTarget: document.body })); });

    const inputs = [...document.querySelectorAll<HTMLInputElement>("#plan-keys input[data-plan-key]")];
    check(inputs.map((field) => field.dataset.planKey).join() === "glm", "只为打开的 GLM 显示 API Key 输入框");
    const input = inputs[0];
    const row = input.closest<HTMLElement>(".settings-row")!;
    await until(() => row.querySelector("[data-plan-key-status]"));
    const hint = () => row.querySelector("[data-plan-key-status]")?.textContent;
    const buttons = () => [...row.querySelectorAll("button:not([role=combobox])")].map((button) => button.textContent);
    check(input.type === "password" && input.autocomplete === "off" && hint() === "未保存" && buttons().join() === "保存", "密码框，未保存时只有保存按钮");
    check(row.querySelector(".select-control__trigger")?.textContent === "智谱（bigmodel.cn）", "GLM 的 Key 旁边能选平台，默认智谱");
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, "sk-secret-123");
      input.dispatchEvent(new Event("input", { bubbles: true }));
    });
    const save = () => [...row.querySelectorAll<HTMLButtonElement>("button")].find((button) => button.textContent === "保存")!;
    await act(async () => save().click());
    await until(() => hint() === "已保存，查到了额度");
    check(keyWrites.join() === "glm:sk-secret-123:bigmodel" && input.value === "" && buttons().join() === "保存,删除", `默认按智谱保存，保存后立即查一次并清空输入框：${hint()}`);
    check(!document.body.innerHTML.includes("sk-secret-123") && input.placeholder === "已保存，粘贴新的 Key 可替换" && save().disabled, "保存后页面里不再有这个 Key");
    await act(async () => row.querySelector<HTMLButtonElement>(".select-control__trigger")!.click());
    await act(async () => row.querySelector<HTMLElement>('[role="option"][data-value="zai"]')!.click());
    check(!save().disabled, "已保存的 Key 换平台时不用重填就能保存");
    await act(async () => save().click());
    await until(() => hint()?.startsWith("已保存，但查询失败"));
    check(keyWrites[keyWrites.length - 1] === "glm::zai" && Boolean(hint()?.endsWith("也可能是平台选错了")), `换平台只改平台，查询失败写在设置页：${hint()}`);
    await act(async () => [...row.querySelectorAll<HTMLButtonElement>("button")].find((button) => button.textContent === "删除")!.click());
    await until(() => hint() === "未保存");
    check(keyWrites[keyWrites.length - 1] === "glm::" && hint() === "未保存", "删除时传空 Key，回到未保存");

    const configInput = document.querySelector<HTMLInputElement>("#plan-keys-config input[data-plan-key]")!;
    const configRow = configInput.closest<HTMLElement>(".settings-row")!;
    const configHint = () => configRow.querySelector("[data-plan-key-status]")?.textContent;
    await until(() => configHint() === "已从 Claude Code 配置读取，不用手填");
    check(configInput.placeholder === "已从 Claude Code 读取；粘贴别的 Key 可改用它" && [...configRow.querySelectorAll("button")].map((button) => button.textContent).join() === "保存", "Claude Code 配置里有 Key 时说明不用手填，也不给删除按钮");

    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
    console.error(error);
  }
}

await act(async () => { createRoot(document.getElementById("fixture")!).render(<StrictMode><Fixture /><Fixture all /><Fixture hoverOnly /><Fixture compactBar /></StrictMode>); });
const keysHost = Object.assign(document.createElement("div"), { id: "plan-keys" });
document.getElementById("fixture")!.after(keysHost);
const keyProviders = USAGE_PROVIDERS.filter(isPlan).filter((provider) => provider.id === "glm" || !automated);
await act(async () => { createRoot(keysHost).render(<>{keyProviders.map((provider) => <PlanKeyField key={provider.id} provider={provider} />)}</>); });
const configKeysHost = Object.assign(document.createElement("div"), { id: "plan-keys-config" });
keysHost.after(configKeysHost);
const kimi = USAGE_PROVIDERS.filter(isPlan).find((provider) => provider.id === "kimi")!;
if (automated) await act(async () => { createRoot(configKeysHost).render(<PlanKeyField provider={kimi} />); });
if (automated) await runChecks();
else {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: false });
  await new Promise((resolve) => setTimeout(resolve, 50));
  anchor().dispatchEvent(new PointerEvent("pointerover", { bubbles: true }));
  results.textContent = "演示：仪表槽位里的用量同心双环（外 5 小时、内 7 天）和悬停卡片，下面是五家圆环与 WorkBuddy / DSH 悬停项。加 ?test=1 运行检查。";
}
