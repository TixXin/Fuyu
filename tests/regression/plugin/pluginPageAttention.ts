import { ipc, locale, market } from "./pluginPageMocks";

interface AttentionCheckTools {
  check: (condition: unknown, message: string) => void;
  click: (element: Element | null | undefined) => Promise<void>;
  settle: () => Promise<void>;
  within: (key: string, selector: string) => HTMLElement | null;
  all: (key: string, selector: string) => HTMLElement[];
  row: (key: string, id: string) => HTMLElement | null;
  rowAction: (key: string, id: string, action: string) => HTMLElement | null | undefined;
  dialog: (id: string) => HTMLElement | null;
  press: (element: Element, key: string) => Promise<void>;
  opened: string[];
  takeMarketViewRequest: () => { detail?: string } | null;
}

export async function checkAttention({ check, click, settle, within, all, row, rowAction, dialog, press, opened, takeMarketViewRequest }: AttentionCheckTools) {
  check(within("attention", "[data-banner='attention']") && row("attention", "@someone/shady")?.querySelector("[data-note='revoked']"), "Attention: a banner counts plugins that need a look; a revoked plugin says so");
  await click(rowAction("attention", "@someone/todo-sync", "turnOnProvider"));
  await settle();
  check(ipc.calls.includes("builtin:todos=true"), "A plugin waiting on a switched-off feature offers to turn that feature on");
  const downNote = row("providerDown", "@someone/todo-sync")?.querySelector("[data-note='waiting']");
  const [stopped, starting] = locale === "en" ? ["To-dos stopped after an error", "to be ready"] : ["「待办」出错停下了", "准备好"];
  check(downNote?.textContent?.includes(stopped) && !downNote.textContent.includes(starting) && !rowAction("providerDown", "@someone/todo-sync", "turnOnProvider"), "A plugin waiting on a built-in feature that stopped after errors says it stopped, not that it is getting ready (issue #1423)");
  await click(rowAction("providerDown", "@someone/todo-sync", "diagnostics"));
  await settle();
  const todoSync = dialog("@someone/todo-sync");
  check(todoSync?.querySelector("[data-tab='diagnosis']")?.getAttribute("aria-selected") === "true" && !opened.includes("providerDown:pluginDiagnostics"), "and opens that plugin's own diagnosis, not the memory page");
  await press(todoSync!, "Escape");
  const needsStocks = row("requires", "@someone/portfolio")?.querySelector<HTMLElement>("[data-note='requires']");
  check(needsStocks?.textContent?.includes(locale === "en" ? "Stock ticker" : "股票行情") && !needsStocks.textContent.includes("@someone/stocks") && !needsStocks.textContent.includes("^1.0.0"), "A plugin missing another one names it the way the market does, without ids or version ranges");
  await click(rowAction("requires", "@someone/portfolio", "getRequired"));
  check(opened.includes("requires:pluginMarket") && takeMarketViewRequest()?.detail === "@someone/stocks", "and its button opens that plugin in the market");
  await click(rowAction("requires", "@someone/meetings", "turnOnRequired"));
  await settle();
  check(market.calls.includes("enabled:@someone/clock=true"), "When the needed plugin is only switched off, the button turns it on");
  await click(within("attention", "[data-action='only-attention']"));
  check(all("attention", ".plugin-row").length === 2 && within("attention", "[data-filter='attention']")?.getAttribute("aria-pressed") === "true", "Show only these filters the list to the plugins that need attention");
}
