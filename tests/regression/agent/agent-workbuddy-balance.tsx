import { act, StrictMode } from "react";
import type { Root } from "react-dom/client";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { AgentSessionsPanel } from "../../../src/desktop/ui/features/agent-status/AgentSessionsPanel";
import type { AgentSessionSummary } from "../../../src/desktop/ui/features/agent-status/api";
import { OPEN_BALANCE_SETTINGS_ACTION } from "../../../src/desktop/ui/features/agent-status/plugin/widgets";
import { DEFAULT_USAGE_VIEW, type AgentUsages, type UsageView } from "../../../src/desktop/ui/features/agent-status/usage";
import { useIslandAction } from "../../../src/desktop/ui/features/plugin-kernel/useIslandContributions";
import type { WorkbuddyBalance, WorkbuddyEdition } from "../../../src/desktop/ui/lib/agent-usage/types";
import { until } from "../shared/pollUntil";

type Context = { root: Root; sessions: AgentSessionSummary[]; usages: AgentUsages; check: (condition: unknown, label: string) => void };

const READY: WorkbuddyBalance = { state: "ready", remaining: 3394.28, total: 4000, used: 605.72, unlimited: false, parts: { base: 500, gift: 0, purchased: 0, reward: 2894.28 }, plan: "Pro", updatedAt: Date.now() };
const NOTHING: WorkbuddyBalance = { ...READY, remaining: null, total: null, used: null, parts: null, updatedAt: null };
let settingsOpened = 0;

function SettingsAction() {
  useIslandAction(OPEN_BALANCE_SETTINGS_ACTION, () => { settingsOpened += 1; });
  return null;
}

export async function checkWorkbuddyBalance({ root, sessions, usages, check }: Context) {
  let round = 0;
  const show = (view: Partial<UsageView>, balance: WorkbuddyBalance, editions: WorkbuddyEdition[] = ["cn"]) => act(async () => {
    const workbuddy = { ...usages.credits.workbuddy!, editions, balance };
    round += 1;
    root.render(<StrictMode><I18nProvider><SettingsAction /><AgentSessionsPanel key={round} sort="recent" sessions={sessions} hostDisplay="both" showUsage usages={{ ...usages, credits: { workbuddy } }} usageView={{ ...DEFAULT_USAGE_VIEW, ...view }} /></I18nProvider></StrictMode>);
  });
  const text = (selector: string) => [...document.querySelectorAll<HTMLElement>(selector)].pop()?.textContent ?? "";
  const links = () => document.querySelectorAll(".agent-usage-tile .agent-credits-link, .agent-usage .agent-credits-link").length;

  await show({ layout: "tiles", show: "remaining" }, READY);
  check(text(".agent-usage-tile__big") === "3,394可用积分" && text(".agent-usage-tile__sub--credit") === "已用 606 · 基础 500 · 奖励 2,894" && links() === 0, `选「剩余」时主数字是可用积分，下面写已用和构成：${text(".agent-usage-tile")}`);
  await show({ layout: "tiles", show: "used" }, READY);
  check(text(".agent-usage-tile__big") === "8,930已用积分 · 7 天" && text(".agent-usage-tile__sub--credit") === "可用 3,394 · 今日已用 1,240", `选「已用」时主数字是已用，下面写可用：${text(".agent-usage-tile")}`);
  for (const layout of ["chips", "strip", "ruler", "lead", "rings"] as const) {
    const item = { chips: ".agent-usage-chip", strip: ".agent-usage-strip__item", ruler: ".agent-usage-ruler__cash .agent-usage-chip", lead: ".agent-usage-lead__item", rings: ".agent-usage-ring" }[layout];
    await show({ layout, show: "remaining", ringStyle: "withNumber" }, READY);
    const left = text(item);
    await show({ layout, show: "used", ringStyle: "withNumber" }, READY);
    const used = text(item);
    check(left.includes("3,394可用积分· 已用 606") && used.includes("8,930已用积分 · 7 天· 可用 3,394"), `${layout}：两个数都写，主数字跟着选的那个：${left} / ${used}`);
  }
  await show({ layout: "chips", show: "remaining" }, { ...READY, used: null, total: null });
  check(text(".agent-usage-chip").includes("3,394可用积分· 7 天已用 8,930"), `没有总量时用本地记下的 7 天已用：${text(".agent-usage-chip")}`);
  const page = document.getElementById("fixture")!;
  const width = page.style.width;
  for (const layout of ["chips", "tiles", "table", "ruler", "lead"] as const) {
    page.style.width = "300px";
    await show({ layout, show: "remaining" }, READY);
    const box = document.querySelector<HTMLElement>(".agent-usage-box")!;
    const edge = box.getBoundingClientRect().right + 0.5;
    const spills = [...box.querySelectorAll<HTMLElement>(".agent-usage-chip, .agent-usage-tile, .agent-usage, .agent-usage-lead__item")].filter((node) => node.getBoundingClientRect().right > edge);
    check(spills.length === 0, `${layout}：面板窄到 300px 也不溢出（${spills.length}）`);
  }
  page.style.width = width;
  await show({ layout: "rings", show: "remaining" }, READY);
  const dash = Number.parseFloat(document.querySelector(".agent-usage-ring__arc--credit")?.getAttribute("stroke-dasharray") ?? "");
  check(Math.abs(dash - 84.9) < 0.11, `圆环按可用占总量画：${dash}`);
  await show({ layout: "rings", show: "remaining" }, { ...NOTHING, unlimited: true, updatedAt: Date.now() });
  check(!document.querySelector(".agent-usage-ring__arc--credit") && text(".agent-usage-ring__money") === "不限额", "企业账号不限额时写「不限额」，不画圆环");

  for (const [state, wanted] of [["notRunning", "打开 WorkBuddy 后可显示可用积分"], ["notConnected", "WorkBuddy 开着，但浮屿没连上它"], ["signedOut", "请先在 WorkBuddy 里登录"], ["accessDenied", "以管理员身份运行"], ["rateLimited", "查得太频繁"], ["unrecognized", "WorkBuddy 更新后暂时读不到"], ["untrusted", "已停止连接"], ["unreported", "没有给出可用积分"], ["failed", "暂时读不到"]] as const) {
    await show({ layout: "table", show: "remaining" }, { ...NOTHING, state });
    const line = text(".agent-usage__credit");
    check(line.includes("已用积分") && line.includes(wanted) && !/可用积分 0/.test(line) && links() === 1, `${state}：写原因，不写成 0，留着「查看积分」：${line}`);
  }
  const missing: WorkbuddyBalance = { ...NOTHING, state: "notConnected" };
  await show({ layout: "tiles", show: "remaining" }, missing);
  check(text(".agent-usage-tile__big") === "—可用积分" && text(".agent-usage-tile__sub--credit > span") === "开着但没连上 · 7 天已用 8,930" && !text(".agent-usage-tile").includes("打开 WorkBuddy"), `开着但没连上：不叫人去打开，已用也不占可用的位置：${text(".agent-usage-tile")}`);
  await show({ layout: "tiles", show: "used" }, missing);
  check(text(".agent-usage-tile__big") === "8,930已用积分 · 7 天" && text(".agent-usage-tile__sub--credit") === "可用 — · 开着但没连上 · 今日已用 1,240", `选「已用」而读不到可用时，写明可用是空的和原因：${text(".agent-usage-tile")}`);
  await show({ layout: "chips", show: "remaining" }, missing);
  const leftChip = text(".agent-usage-chip");
  await show({ layout: "chips", show: "used" }, missing);
  check(leftChip.includes("—可用积分· 开着但没连上") && !leftChip.includes("8,930") && text(".agent-usage-chip").includes("8,930已用积分 · 7 天· 可用 —"), `胶囊里读不到可用时也不只剩一个已用的数：${leftChip} / ${text(".agent-usage-chip")}`);
  await show({ layout: "table", show: "remaining" }, { ...READY, state: "notRunning" });
  check(/^可用积分 3,394 · 已用 606 · .+的结果 · WorkBuddy 没开 · 基础 500 · 奖励 2,894$/.test(text(".agent-usage__credit")), `WorkBuddy 关了，上次的数还在，写明是什么时候的：${text(".agent-usage__credit")}`);

  await show({ layout: "table", show: "remaining" }, { ...READY, parts: null, state: "saved" });
  check(/^可用积分 3,394 · 已用 606 · .+的结果 · 还没刷新$/.test(text(".agent-usage__credit")) && links() === 0, `重启后先显示上次的数和读到的时间：${text(".agent-usage__credit")}`);

  await show({ layout: "tiles", show: "used" }, { ...READY, state: "notRunning" }, ["ai", "cn"]);
  check(/^可用 3,394 · 国内版 · .+的结果 · WorkBuddy 没开 · 今日已用 1,240$/.test(text(".agent-usage-tile__sub--credit")), `选「已用」时，可用是上次的数、只算国内版，也写明：${text(".agent-usage-tile__sub--credit")}`);
  await show({ layout: "chips", show: "used" }, READY, ["ai", "cn"]);
  const anchor = [...document.querySelectorAll<HTMLElement>(".agent-usage-chip")].pop()!.closest<HTMLElement>(".island-hover-card__anchor")!;
  await act(async () => { anchor.dispatchEvent(new PointerEvent("pointerover", { bubbles: true, clientX: 10, clientY: 10 })); });
  const card = (await until(() => document.querySelector<HTMLElement>(".island-hover-card--interactive")))!;
  check(card.textContent?.includes("国内版 · 可用积分3,394") && card.textContent.includes("已用（共 4,000）606") && card.textContent.includes("通过本机的 WorkBuddy 读取，可在设置里关掉") && !card.textContent.includes("读不到余额"), `悬停卡片写可用积分和怎么读到的：${card.textContent}`);
  await act(async () => { card.querySelector<HTMLButtonElement>("[data-balance-settings]")!.click(); });
  check(settingsOpened === 1, "卡片里能点到设置里的开关");
  await act(async () => { anchor.dispatchEvent(new PointerEvent("pointerout", { bubbles: true, relatedTarget: document.body })); });
  await until(() => !document.querySelector(".island-hover-card"));
}
