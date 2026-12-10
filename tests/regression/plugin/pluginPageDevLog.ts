import { TRANSLATIONS } from "../../../src/desktop/ui/i18n";
import type { DevLogLine, DevPluginTools } from "../../../src/desktop/ui/windows/settings/pluginDevLog";
import type { PluginHostView, PluginStatus } from "../../../src/desktop/ui/windows/settings/usePluginHostStatus";
import { locale, NORMAL, PLUGIN } from "./pluginPageMocks";

const text = TRANSLATIONS[locale].settings.pluginHost.page.devTools;
const now = Date.now();
export const devCalls: string[] = [];
let lines: DevLogLine[] = [
  { at: now - 9000, kind: "status", level: "info", window: null, text: "running" },
  { at: now - 8000, kind: "log", level: "info", window: null, text: "loaded 3 cups for today" },
  { at: now - 7000, kind: "log", level: "warn", window: "island", text: "slow render" },
  { at: now - 6000, kind: "error", level: "error", window: "island", text: "TypeError: Cannot read properties of null (reading 'focus')\n    at fuyu-plugin://localhost/dev/hello/dist/island.js:12:9" },
  { at: now - 5000, kind: "error", level: "error", window: null, text: `Error: ${"a-very-long-unbroken-token-".repeat(8)}` },
];
const tools: DevPluginTools = {
  read: async (plugin) => (devCalls.push(`read:${plugin}`), lines),
  clear: async (plugin) => {
    devCalls.push(`clear:${plugin}`);
    lines = [];
  },
  reload: async (plugin) => void devCalls.push(`reload:${plugin}`),
};
const HELLO: PluginStatus = { ...PLUGIN.hello, devLog: { unseenErrors: 2, lastErrorAt: now - 5000 } };
const SEEN: PluginStatus = { ...HELLO, devLog: { unseenErrors: 0, lastErrorAt: now - 5000 } };

export function devStages(open: (plugins: PluginHostView["plugins"], more?: Partial<PluginHostView>) => PluginHostView) {
  return [
    { key: "dev", title: "开发中的插件 / Development plugin", view: open([...NORMAL, HELLO], { devTools: tools }) },
    { key: "narrow-dev", title: "窄窗口 / Narrow", view: open([...NORMAL, HELLO], { devTools: tools }), narrow: true },
  ];
}

interface DevCheckTools {
  check: (condition: unknown, message: string) => void;
  click: (element: Element | null | undefined) => Promise<void>;
  settle: (ms?: number) => Promise<void>;
  row: (key: string, id: string) => HTMLElement | null;
  showView: (key: string, view: PluginHostView) => Promise<void>;
  open: (plugins: PluginHostView["plugins"], more?: Partial<PluginHostView>) => PluginHostView;
}

export async function checkDevTools({ check, click, settle, row, showView, open }: DevCheckTools) {
  const hello = () => row("dev", "hello");
  const dot = hello()?.querySelector<HTMLElement>(".plugin-row__dev-dot");
  check(dot?.dataset.devUnseen === "2" && dot.getAttribute("aria-label") === text.unseen(2), "Development plugin: a red dot next to its name counts the errors not seen yet");
  check(hello()?.querySelector("[data-row-action='devLog']")?.textContent === text.log && hello()?.querySelector("[data-row-action='devReload']")?.textContent === text.reload, "and its row has Log and Reload buttons");
  check(!row("dev", "@fuyu/weather")?.querySelector(".plugin-row__dev, .plugin-row__dev-dot"), "Installed plugins get neither the buttons nor the dot");

  await click(hello()?.querySelector("[data-row-action='devReload']"));
  check(devCalls.includes("reload:hello"), "Reload asks the host to load the development plugin again");

  await click(hello()?.querySelector("[data-row-action='devLog']"));
  await settle();
  const dialog = document.querySelector<HTMLElement>("[data-dev-log='hello']");
  const items = [...(dialog?.querySelectorAll<HTMLElement>(".plugin-devlog__line") ?? [])];
  check(devCalls.includes("read:hello") && items.length === 5, "Log opens the plugin's recent development log");
  check(items[3]?.dataset.level === "error" && items[3].textContent?.includes("(island) TypeError") && items[2]?.dataset.level === "warn", "Lines keep their level and say which window they came from");
  const list = dialog?.querySelector<HTMLElement>(".plugin-devlog__list");
  check(list && list.scrollWidth <= list.clientWidth + 1, "A long unbroken line wraps instead of scrolling sideways");

  await showView("dev", open([...NORMAL, SEEN], { devTools: tools }));
  check(!hello()?.querySelector(".plugin-row__dev-dot"), "Once the host reports the errors as seen, the dot goes away");

  await click(dialog?.querySelector("[data-action='dev-log-reload']"));
  check(devCalls.filter((call) => call === "reload:hello").length === 2, "The log can reload the plugin too");
  await click(dialog?.querySelector("[data-action='dev-log-clear']"));
  await settle();
  check(devCalls.includes("clear:hello") && document.querySelector("[data-dev-log='hello'] [data-dev-log-empty]")?.textContent === text.empty, "Clear empties the log and says how lines get there");
  await click(document.querySelector("[data-dev-log='hello'] .plugin-dialog__head-actions button"));
  check(!document.querySelector("[data-dev-log='hello']"), "The log closes");

  const narrow = row("narrow-dev", "hello")?.querySelector<HTMLElement>(".plugin-row__dev");
  check(narrow && narrow.scrollWidth <= narrow.clientWidth + 1, "Narrow: the development buttons fit");
}
