import { act, StrictMode, type ReactNode } from "react";
import type { Root } from "react-dom/client";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { AgentSessionsPanel } from "../../../src/desktop/ui/features/agent-status/AgentSessionsPanel";
import type { AgentSettingValues } from "../../../src/desktop/ui/features/agent-status/agentSettings";
import type { AgentSessionSummary } from "../../../src/desktop/ui/features/agent-status/api";
import { DEFAULT_USAGE_VIEW, type AgentUsages, type UsageView } from "../../../src/desktop/ui/features/agent-status/usage";

type Context = { root: Root; sessions: AgentSessionSummary[]; usages: AgentUsages; check: (condition: unknown, label: string) => void };

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
const labels = (selector: string) => [...document.querySelectorAll<HTMLElement>(selector)].map((node) => node.getAttribute("aria-label"));

export async function checkUsageLayouts({ root, sessions, usages, check }: Context) {
  const show = async (node: ReactNode) => {
    await act(async () => {
      root.render(<StrictMode><I18nProvider>{node}</I18nProvider></StrictMode>);
      await wait(30);
    });
  };
  const panel = (view: Partial<UsageView>, onChange?: (patch: Partial<AgentSettingValues>) => void) => (
    <AgentSessionsPanel sort="recent" sessions={sessions} hostDisplay="both" showUsage usages={usages} usageView={{ ...DEFAULT_USAGE_VIEW, ...view, onChange }} />
  );

  await show(panel({}));
  const chips = labels(".agent-usage-chip");
  check(document.querySelector(".agent-usage-box")?.getAttribute("data-layout") === "chips" && !document.querySelector(".agent-usage-table"), "默认布局是一行胶囊，不再是表格");
  check(chips.join() === "Claude Code 用量 5 小时 27%,Codex 用量 7 天 91%,Antigravity 用量 Gemini 3 Pro 30%,WorkBuddy 用量 已用积分：今日 1,240 · 7 天 8,930", `每家一颗胶囊，只写最紧的那项，积分写数和单位：${chips}`);
  const chipRows = new Set([...document.querySelectorAll<HTMLElement>(".agent-usage-chip")].map((chip) => Math.round(chip.getBoundingClientRect().top)));
  check(chipRows.size === 1, `四家的胶囊在一行里放得下：${chipRows.size} 行`);
  const workbuddy = [...document.querySelectorAll<HTMLElement>(".agent-usage-chip")][3];
  check(workbuddy.querySelector(".agent-usage-chip__money")?.textContent === "8,930" && workbuddy.querySelector(".agent-usage-chip__label")?.textContent === "已用积分 · 7 天", "WorkBuddy 胶囊写明是 7 天已用的积分");

  await show(panel({ style: "ring" }));
  check(document.querySelectorAll(".agent-usage-chip .mini-ring").length === 3, "胶囊跟着额度样式：圆环样式每颗百分比胶囊带一个环");

  await show(panel({ layout: "tiles", reset: "off" }));
  const tiles = [...document.querySelectorAll<HTMLElement>(".agent-usage-tile")];
  check(tiles.length === 4 && tiles[1].querySelector(".agent-usage-tile__big")?.textContent === "91%7 天" && tiles[1].querySelector(".agent-usage-tile__sub")?.textContent === "+1", `小方块：大数字写最紧的，关掉重置时间后只写还有几项：${tiles[1]?.textContent}`);

  await show(panel({ layout: "lead" }));
  const lead = document.querySelector<HTMLElement>(".agent-usage-lead__main");
  check(lead?.getAttribute("aria-label") === "Codex 用量 7 天 91%" && lead.textContent?.includes("最紧 · Codex 7 天"), `最紧的领头：所有家里用得最多的那项单独一行：${lead?.textContent}`);
  check(labels(".agent-usage-lead__item").join() === "Claude Code 用量 5 小时 27%,Antigravity 用量 Gemini 3 Pro 30%,WorkBuddy 用量 已用积分：今日 1,240 · 7 天 8,930", "其余几家排在第二行");
  check([...document.querySelectorAll(".agent-usage-lead__item")].pop()?.textContent === "8,930已用积分 · 7 天", "最紧的领头里积分也写明已用，不只有一个数字");
  const toggle = document.querySelector<HTMLButtonElement>(".agent-usage-lead__toggle")!;
  await act(async () => { toggle.click(); await wait(20); });
  check(toggle.getAttribute("aria-expanded") === "true" && document.querySelectorAll(".agent-usage-lead__all .agent-usage").length === 4 && toggle.textContent === "收起", "点「全部额度」展开成表格，按钮变成收起");

  await show(panel({ layout: "strip" }));
  check(document.querySelector(".agent-usage-box")?.getAttribute("data-layout") === "strip" && document.querySelectorAll(".agent-usage-strip__item").length === 4, "极简细条：无胶囊一行列出四家额度");

  await show(panel({ layout: "rings" }));
  const ringItems = [...document.querySelectorAll<HTMLElement>(".agent-usage-ring")];
  const ringIcons = [...document.querySelectorAll<HTMLElement>(".agent-usage-ring__icon .agent-provider-icon")];
  check(
    document.querySelector(".agent-usage-box")?.getAttribute("data-layout") === "rings"
      && document.querySelector(".agent-usage-rings")?.getAttribute("data-ring-style") === "hoverExpand"
      && ringItems.length === 4
      && ringIcons.length === 4
      && document.querySelectorAll(".agent-usage-ring--credit").length === 1,
    `紧凑圆环：默认悬停展开，含积分在内全部统一成带居中图标的圆环：${ringItems.length}/${ringIcons.length}`,
  );
  const firstRing = ringItems[0];
  const firstGlyph = firstRing.querySelector<HTMLElement>(".agent-usage-ring__glyph")!;
  const firstClip = firstRing.querySelector<HTMLElement>(".agent-usage-ring__expand-clip")!;
  check(
    document.querySelectorAll(".agent-usage-ring--expandable .agent-usage-ring__expand").length === 4
      && document.querySelector(".agent-usage-ring--credit .agent-usage-ring__expand")?.textContent?.includes("8,930")
      && getComputedStyle(firstRing).pointerEvents === "none"
      && getComputedStyle(firstClip).pointerEvents === "none"
      && getComputedStyle(firstGlyph).pointerEvents === "auto"
      && Math.round(firstClip.getBoundingClientRect().width) === 0,
    "悬停展开样式仅圆环本体接收鼠标事件，展开区不拦截指针且静息宽度为 0",
  );

  await show(panel({ layout: "rings", ringStyle: "withNumber" }));
  check(
    document.querySelectorAll(".agent-usage-rings--withNumber .agent-usage-ring .agent-usage__value").length === 3
      && document.querySelectorAll(".agent-usage-rings--withNumber .agent-usage-ring--credit .agent-usage-ring__money").length === 1,
    "环 + 数字样式每颗圆环右侧直接标出百分比或积分数值",
  );

  await show(panel({ layout: "rings", ringStyle: "concentric" }));
  check(document.querySelectorAll(".agent-usage-rings--concentric .agent-usage-ring__svg circle.agent-usage-ring__track").length >= 5, "同心双环样式按内外同心圆绘出双窗口");

  await show(panel({ layout: "rings", ringStyle: "dockTray" }));
  check(document.querySelectorAll(".agent-usage-rings--dockTray .agent-usage-ring").length === 4, "托盘底座样式把全部圆环统一收进托盘");

  await show(panel({ layout: "ruler" }));
  const pins = [...document.querySelectorAll<HTMLElement>(".agent-usage-ruler__pin")];
  const spots = pins.map((pin) => Number.parseFloat(pin.style.left));
  check(pins.length === 3 && spots[0] === 27 && spots[1] === 91 && spots[2] === 40, `水位刻度：每家一枚标记，挨得近的错开：${spots}`);
  check(document.querySelectorAll(".agent-usage-ruler__cash .agent-usage-chip").length === 1, "没有百分比的积分放在刻度下面");

  const expiredUsages = { ...usages, claude: usages.claude && { ...usages.claude, updatedAt: usages.readAt - 10 * 86_400_000, fiveHour: { name: "", used: 29, resetsAt: usages.readAt - 9 * 86_400_000 }, sevenDay: null, models: [] } };
  await show(<AgentSessionsPanel sort="recent" sessions={sessions} hostDisplay="both" showUsage usages={expiredUsages} usageView={DEFAULT_USAGE_VIEW} />);
  const expired = document.querySelector<HTMLElement>(".agent-usage-chip--expired");
  check(expired?.getAttribute("aria-label") === "Claude Code 用量 已过期 · 10 天前" && !labels(".agent-usage-chips .agent-usage-chip").some((label) => label?.startsWith("Claude Code")),
    `Claude 的额度全都过了重置时间时不消失，变成一颗灰的「已过期」：${expired?.getAttribute("aria-label")}`);
  const fix = document.querySelector<HTMLButtonElement>(".agent-usage-expired .agent-usage-fix");
  check(fix?.textContent === "修复" && expired?.closest(".island-hover-card__anchor")?.nextElementSibling === fix, `Claude 过期的胶囊旁边有「修复」，点了直接重装钩子：${fix?.textContent}`);

  const signedOut: AgentUsages = {
    ...usages,
    claude: usages.claude && { ...usages.claude, source: "claudeDesktop", updatedAt: usages.readAt - 2 * 86_400_000, error: { kind: "noCredentials", message: "" } },
    cost: { claude: { fiveHour: 12.5, blockStart: null, blockEnd: null, today: 1888, week: 23456, unpriced: [] }, codex: { fiveHour: 0, blockStart: null, blockEnd: null, today: 0, week: 0, unpriced: [] }, dayStart: 0, weekStart: 0, readAt: usages.readAt, pricesUpdatedAt: null },
  };
  await show(<AgentSessionsPanel sort="recent" sessions={sessions} hostDisplay="both" showUsage usages={signedOut} usageView={{ ...DEFAULT_USAGE_VIEW, layout: "rings" }} />);
  const claudeRing = document.querySelector<HTMLElement>(".agent-usage-ring")!.parentElement!;
  await act(async () => { claudeRing.dispatchEvent(new PointerEvent("pointerover", { bubbles: true, clientX: 10, clientY: 10 })); });
  await act(async () => { await wait(260); });
  const cardLines = [...document.querySelectorAll<HTMLElement>(".island-hover-card__line > span:last-child")];
  const cut = cardLines.filter((line) => line.scrollWidth > line.clientWidth).map((line) => line.textContent);
  check(
    cut.length === 0
      && !cardLines.some((line) => line.textContent?.includes("命令行还没登录"))
      && cardLines.some((line) => line.textContent?.includes("claude auth login"))
      && cardLines.some((line) => line.textContent?.startsWith("估算花费"))
      && cardLines.some((line) => line.textContent?.endsWith("来自 Claude 桌面应用")),
    `只登录了 Claude 桌面应用时，悬停卡片写明怎么恢复更新，不催登录命令行，也不截断：${cut.join("｜") || cardLines.map((line) => line.textContent).join("｜")}`,
  );
  await act(async () => { claudeRing.dispatchEvent(new PointerEvent("pointerout", { bubbles: true, relatedTarget: document.body })); });
  await act(async () => { await wait(260); });

  const day = 86_400_000;
  const agy: AgentUsages = {
    ...usages,
    claude: null,
    codex: null,
    credits: {},
    others: {
      antigravity: {
        updatedAt: usages.readAt,
        plan: null,
        source: "antigravityCloud",
        fiveHour: { name: "gemini5h", used: 0, resetsAt: usages.readAt + day / 6 },
        sevenDay: { name: "gemini7d", used: 74, resetsAt: usages.readAt + 2.9 * day },
        models: [{ name: "3p5h", used: 0, resetsAt: null }, { name: "3p7d", used: 85, resetsAt: usages.readAt + 3 * day }],
      },
    },
  };
  await show(<AgentSessionsPanel sort="recent" sessions={sessions} hostDisplay="both" showUsage usages={agy} usageView={{ ...DEFAULT_USAGE_VIEW, layout: "rings" }} />);
  const agyRing = document.querySelector<HTMLElement>(".agent-usage-ring")!;
  const brief = agyRing.querySelector(".agent-usage-ring__expand")?.textContent;
  check(brief === "Gemini 7 天74%·Claude / GPT 7 天85%+2", `Antigravity 展开时每组写最紧的一项：${brief}`);
  await act(async () => { agyRing.parentElement!.dispatchEvent(new PointerEvent("pointerover", { bubbles: true, clientX: 10, clientY: 10 })); });
  await act(async () => { await wait(260); });
  const rows = [...document.querySelectorAll<HTMLElement>(".island-hover-card__line")];
  const headings = rows.filter((row) => row.classList.contains("island-hover-card__line--heading")).map((row) => row.textContent);
  const values = rows.flatMap((row) => row.querySelector<HTMLElement>(".island-hover-card__value") ?? []);
  check(
    headings.join() === "Gemini,Claude / GPT"
      && values.map((value) => value.textContent).join() === "74%,0%,85%,0%"
      && new Set(values.map((value) => Math.round(value.getBoundingClientRect().right))).size === 1
      && rows.every((row) => [...row.children].every((cell) => cell.scrollWidth <= cell.clientWidth || cell.clientWidth === 0)),
    `Antigravity 的卡片分 Gemini 和 Claude / GPT 两组，先 7 天后 5 小时，数字靠右对齐：${rows.map((row) => row.textContent).join("｜")}`,
  );
  await act(async () => { agyRing.parentElement!.dispatchEvent(new PointerEvent("pointerout", { bubbles: true, relatedTarget: document.body })); });
  await act(async () => { await wait(260); });

  const patches: Partial<AgentSettingValues>[] = [];
  await show(panel({ layout: "tiles" }, (patch) => patches.push(patch)));
  await act(async () => {
    document.querySelector(".agent-usage-box")!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
    await wait(20);
  });
  const menuSelector = ".row-menu [role='menuitemradio'], .row-menu [role='menuitemcheckbox']";
  const items = [...document.querySelectorAll<HTMLButtonElement>(menuSelector)].map((item) => item.textContent);
  check(items.slice(0, 7).join() === "极简细条,一行胶囊,紧凑圆环,小方块,最紧的领头,刻度条,表格" && items.includes("重置时间") && !items.includes("只看最紧的一项"), `右键菜单先换布局，只列这个布局用得上的选项：${items}`);
  await act(async () => { document.querySelectorAll<HTMLButtonElement>(menuSelector)[5].click(); });
  check(JSON.stringify(patches[patches.length - 1]) === JSON.stringify({ agentUsageLayout: "ruler" }), "在菜单里点水位刻度改布局设置");
  await act(async () => { document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" })); });

  await show(panel({ layout: "rings", ringStyle: "hoverExpand" }, (patch) => patches.push(patch)));
  await act(async () => {
    document.querySelector(".agent-usage-box")!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
    await wait(20);
  });
  const ringMenuItems = [...document.querySelectorAll<HTMLButtonElement>(menuSelector)];
  const ringMenuTexts = ringMenuItems.map((item) => item.textContent);
  check(ringMenuTexts.includes("上下双弧") && ringMenuTexts.includes("悬停展开") && ringMenuTexts.includes("托盘底座"), `紧凑圆环的右键菜单列出全部六种圆环样式：${ringMenuTexts}`);
  await act(async () => { ringMenuItems.find((item) => item.textContent === "同心双环")?.click(); });
  check(JSON.stringify(patches[patches.length - 1]) === JSON.stringify({ agentUsageRingStyle: "concentric" }), "在菜单里切圆环样式写进 agentUsageRingStyle");
  check(ringMenuTexts.includes("已用") && ringMenuTexts.includes("剩余"), `右键菜单支持切换已用/剩余口径：${ringMenuTexts}`);
  await act(async () => { ringMenuItems.find((item) => item.textContent === "剩余")?.click(); });
  check(JSON.stringify(patches[patches.length - 1]) === JSON.stringify({ agentUsageShow: "remaining" }), "在菜单里点剩余写进 agentUsageShow");
  await act(async () => { document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" })); });

  await show(panel({ show: "remaining" }));
  const remainingChips = labels(".agent-usage-chip");
  check(remainingChips[0] === "Claude Code 用量 5 小时 剩余 73%" && remainingChips[1] === "Codex 用量 7 天 剩余 9%", `切到剩余口径后各布局统一展示剩余比例：${remainingChips}`);
  check(remainingChips[3] === "WorkBuddy 用量 已用积分：今日 1,240 · 7 天 8,930 · 读不到余额", `剩余口径下说明 WorkBuddy 的数是已用、读不到余额：${remainingChips[3]}`);

  const columnLefts = () => [...document.querySelectorAll<HTMLElement>(".agent-usage__window, .agent-usage__reset")].map((cell) => Math.round(cell.getBoundingClientRect().left)).join();
  await show(panel({ show: "remaining", layout: "table", hidden: ["workbuddy"] }));
  const alone = columnLefts();
  await show(panel({ show: "remaining", layout: "table" }));
  const creditText = document.querySelector(".agent-usage__credit")?.textContent;
  check(creditText === "已用积分：今日 1,240 · 7 天 8,930 · 读不到余额" && alone !== "" && columnLefts() === alone, `表格里积分那行再长也不推动别家的列：${alone} → ${columnLefts()}`);

  await show(panel({ show: "remaining", layout: "tiles" }));
  const tile = [...document.querySelectorAll<HTMLElement>(".agent-usage-tile")][3];
  check(tile.querySelector(".agent-usage-tile__big")?.textContent === "—可用积分" && tile.querySelector(".agent-usage-tile__sub > span")?.textContent === "读不到余额 · 7 天已用 8,930", `剩余口径的小方块不把已用放在剩余的位置上：${tile.textContent}`);
  await act(async () => { tile.parentElement!.dispatchEvent(new PointerEvent("pointerover", { bubbles: true, clientX: 10, clientY: 10 })); });
  await act(async () => { await wait(260); });
  const hint = [...document.querySelectorAll<HTMLElement>(".island-hover-card__line > span:last-child")].find((line) => line.textContent?.startsWith("读不到余额"));
  check(hint?.textContent === "读不到余额，请在 WorkBuddy 的账户里看" && hint.scrollWidth <= hint.clientWidth, `悬停说明余额去哪看，整句放得下：${hint?.textContent}`);
  await act(async () => { tile.parentElement!.dispatchEvent(new PointerEvent("pointerout", { bubbles: true, relatedTarget: document.body })); });
  await act(async () => { await wait(260); });
}
