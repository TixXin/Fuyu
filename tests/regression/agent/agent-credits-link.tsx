import { act, StrictMode } from "react";
import type { Root } from "react-dom/client";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { AgentSessionsPanel } from "../../../src/desktop/ui/features/agent-status/AgentSessionsPanel";
import type { AgentSessionSummary } from "../../../src/desktop/ui/features/agent-status/api";
import { DEFAULT_USAGE_VIEW, type AgentUsages, type UsageView } from "../../../src/desktop/ui/features/agent-status/usage";
import type { WorkbuddyEdition } from "../../../src/desktop/ui/lib/agent-usage/types";
import { until } from "../shared/pollUntil";

type Context = { root: Root; sessions: AgentSessionSummary[]; usages: AgentUsages; check: (condition: unknown, label: string) => void };

const PLANS_USAGE = { cn: "https://www.workbuddy.cn/profile/plans-usage", ai: "https://www.workbuddy.ai/profile/plans-usage" };
const opened: string[] = [];
const copied: string[] = [];
let browserMissing = false;
let watching = false;

export function creditsLinkIpc(command: string, payload: unknown) {
  if (!watching || command !== "plugin:opener|open_url") return undefined;
  if (browserMissing) throw new Error("no browser");
  opened.push(String((payload as { url: string }).url));
  return null;
}

const links = (scope: string) => [...document.querySelectorAll<HTMLButtonElement>(`${scope} .agent-credits-link`)];
const click = (target: HTMLElement) => act(async () => {
  target.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
  target.click();
});
const point = (type: string, target: Element, relatedTarget: Element | null = null) =>
  act(async () => { target.dispatchEvent(new PointerEvent(type, { bubbles: true, relatedTarget, clientX: 10, clientY: 10 })); });

export async function checkCreditsLink({ root, sessions, usages, check }: Context) {
  watching = true;
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: async (text: string) => { copied.push(text); } } });
  const show = (view: Partial<UsageView>, editions?: WorkbuddyEdition[]) => act(async () => {
    const workbuddy = { ...usages.credits.workbuddy!, editions };
    root.render(<StrictMode><I18nProvider><AgentSessionsPanel key={JSON.stringify([view, editions])} sort="recent" sessions={sessions} hostDisplay="both" showUsage usages={{ ...usages, credits: { workbuddy } }} usageView={{ ...DEFAULT_USAGE_VIEW, ...view }} /></I18nProvider></StrictMode>);
  });

  for (const [layout, scope] of [["tiles", ".agent-usage-tile"], ["table", ".agent-usage"]] as const) {
    await show({ layout, show: "used" }, ["cn"]);
    check(links(scope).length === 0, `${layout}：看「已用」时没写读不到余额，也不多出按钮`);
    await show({ layout, show: "remaining" }, ["cn"]);
    const [link] = links(scope);
    const box = link?.closest(scope)?.getBoundingClientRect();
    const rect = link?.getBoundingClientRect();
    check(links(scope).length === 1 && link.textContent === "查看积分" && box && rect && rect.right <= box.right && rect.bottom <= box.bottom, `${layout}：读不到余额旁边有「查看积分」，没被截掉`);
  }

  await show({ layout: "tiles", show: "remaining" }, ["ai"]);
  await click(links(".agent-usage-tile")[0]);
  await until(() => opened.length > 0);
  check(opened.join() === PLANS_USAGE.ai, `只用国际版时打开国际版的用量页：${opened}`);

  await show({ layout: "chips" }, ["cn"]);
  const chip = [...document.querySelectorAll<HTMLElement>(".agent-usage-chip")].pop()!;
  const anchor = chip.closest<HTMLElement>(".island-hover-card__anchor")!;
  await point("pointerover", anchor);
  const card = (await until(() => document.querySelector<HTMLElement>(".island-hover-card--interactive")))!;
  check(links(".island-hover-card").map((item) => item.textContent).join() === "查看积分" && getComputedStyle(card).pointerEvents === "auto", "悬停卡片里也有「查看积分」，而且点得到");
  await point("pointerout", anchor, document.body);
  await point("pointerover", card, document.body);
  await act(async () => { await new Promise((resolve) => setTimeout(resolve, 400)); });
  check(card.isConnected, "鼠标从胶囊移到卡片上，卡片不会先消失");
  await click(links(".island-hover-card")[0]);
  await until(() => opened.length > 1);
  check(opened[1] === PLANS_USAGE.cn && card.isConnected, `点卡片里的按钮打开国内版的用量页：${opened[1]}`);

  browserMissing = true;
  await click(links(".island-hover-card")[0]);
  await until(() => links(".island-hover-card")[0]?.textContent === "打不开浏览器，点这里复制网址");
  await click(links(".island-hover-card")[0]);
  await until(() => copied.length > 0);
  check(copied.join() === PLANS_USAGE.cn, `浏览器打不开时改成复制网址：${copied}`);
  browserMissing = false;
  await point("pointerout", card, document.body);
  check(await until(() => !document.querySelector(".island-hover-card")), "鼠标离开卡片后卡片收起");

  await show({ layout: "chips" }, ["ai", "cn"]);
  await point("pointerover", [...document.querySelectorAll<HTMLElement>(".agent-usage-chip")].pop()!.closest(".island-hover-card__anchor")!);
  await until(() => links(".island-hover-card").length > 0);
  check(links(".island-hover-card").map((item) => item.textContent).join() === "查看国际版积分,查看国内版积分", "两个版本都用过时各给一个按钮，最近用的在前");
  await point("pointerout", [...document.querySelectorAll<HTMLElement>(".agent-usage-chip")].pop()!.closest(".island-hover-card__anchor")!, document.body);
  await until(() => !document.querySelector(".island-hover-card"));
  watching = false;
}
