import { fileURLToPath } from "node:url";
import { DESKTOP_WIDGET_OPTIONAL_SERVICES, DESKTOP_WIDGET_SLOTS } from "./desktopWidgetTemplate.mjs";

export const SLOTS_USED = Object.freeze(["island.page/v1", "settings.section/v1"]);
export const SERVICES_USED = Object.freeze(["clients", "timers/v1"]);

const ISLAND_FILES = ["src/host.ts", "src/island.tsx", "src/settings.tsx", "src/styles.css", "src/text.ts", "src/timers.ts", "src/useTimers.ts", "tests/host.test.ts", "shots/sample.ts"];
const overlay = (name) => fileURLToPath(new URL(`../template-${name}/`, import.meta.url));

const HOST_ROW = (what) => `| \`src/host.ts\` | the plugin host (Node) | ${what} |`;
const TEST_NOTE = (what) =>
  `\`tests/host.test.ts\` runs the host part in a plugin host in memory (\`createTestHost\` from \`fuyu-plugin/testing\`) and ${what}.`;

const island = {
  summary: { en: "An island page and a settings section, with a host part that uses the timer service", "zh-CN": "岛上一页和设置分节，宿主部分用计时服务" },
  example: "a timer page",
  testScript: "fuyu-plugin test",
  fuyu: () => ({
    categories: ["productivity"],
    host: "dist/host.js",
    client: { island: "dist/island.js", settings: "dist/settings.js" },
    inject: { required: [...SERVICES_USED] },
    slots: [...SLOTS_USED],
  }),
  readme: {
    intro: "It has the three parts a plugin usually has:",
    rows: [
      HOST_ROW("Uses the timer service `timers/v1` and sends the timers to the windows every second while one is running (`ctx.setInterval`)"),
      "| `src/island.tsx` | the island | A page in the slot `island.page/v1`: start a countdown, see the timers |",
      "| `src/settings.tsx` | the settings window | A section in the slot `settings.section/v1`: how many timers, dismiss the finished ones |",
    ],
    notes: [
      TEST_NOTE("checks it with a fake timer service and a clock the test moves"),
      "`shots/sample.ts` is sample data for the island page: `fuyu-plugin preview` and `fuyu-plugin shots` render the page with it, without Fuyu.",
      "`fuyu.client` in `package.json` tells Fuyu which window loads which built file. `src/timers.ts` is shared by both sides; `src/styles.css` is added to the windows by the build.",
    ],
  },
};

const command = {
  summary: { en: "A unified search command that opens a list view with an action panel and a form", "zh-CN": "统一搜索里的命令：打开带动作面板的列表视图和表单" },
  example: "a snippets command with a list view, an action panel and a form",
  testScript: "fuyu-plugin test",
  drop: ISLAND_FILES,
  overlay: overlay("command"),
  fuyu: (options) => ({
    categories: ["productivity"],
    host: "dist/host.js",
    inject: { required: ["commands"] },
    commands: [{ id: "snippets", title: { ...options.displayName }, mode: "view", keywords: ["snippet", "snippets", "短语", "duanyu"] }],
  }),
  readme: {
    intro: "Type its name in unified search (Ctrl+Alt+Space, ⌃⌥⌘Space on a Mac) and press Enter: the command opens a list of snippets that Fuyu draws from the data the host part returns.",
    rows: [
      HOST_ROW("Registers the command and gives it a view (`ctx.commands.view`) and actions (`ctx.commands.onAction`)"),
      "| `src/snippets.ts` | the plugin host | The list, detail and form views, and the snippets they show |",
    ],
    notes: [
      TEST_NOTE("opens the view, runs its actions and saves the form through `commands/v1`, as unified search does"),
      "The command is declared in `fuyu.commands` with `mode: \"view\"`. Enter on a row copies the snippet, Ctrl/⌘+K opens the action panel (details, new snippet, delete), and a saved form updates the open list with `ctx.commands.update`. Older Fuyu without views lists it as a plain command. The snippets live in memory: keep yours under `ctx.dataDir`. Every view type, field and limit is in [command views](https://github.com/TixXin/fuyu/blob/main/docs/architecture/plugins/command-views.md).",
    ],
  },
};

const searchSource = {
  summary: { en: "Results of your own in unified search, copied with Enter", "zh-CN": "往统一搜索里加一组结果，回车复制" },
  example: "a source of symbols in unified search",
  testScript: "fuyu-plugin test",
  drop: ISLAND_FILES,
  overlay: overlay("search-source"),
  fuyu: () => ({
    categories: ["utilities"],
    host: "dist/host.js",
    inject: { optional: ["search.sources"] },
  }),
  readme: {
    intro: "Type a symbol's name in unified search (Ctrl+Alt+Space, ⌃⌥⌘Space on a Mac): its rows show up among the results, and Enter copies the symbol.",
    rows: [
      HOST_ROW("Registers the source inside `ctx.inject([\"search.sources\"], ...)`, so the plugin still starts when unified search is off"),
      "| `src/symbols.ts` | the plugin host | The rows: title, keywords Fuyu matches (pinyin and initials too) and the text Enter copies |",
    ],
    notes: [
      TEST_NOTE("checks the rows the source hands over"),
      "This is a list source (`items`): Fuyu matches it as the user types. A source that has to look things up on every input gives `search` instead, and `run` when Enter should do more than copy.",
    ],
  },
};

const clipboardAction = {
  summary: { en: "An action in the clipboard panel and the selection bar", "zh-CN": "剪贴板面板和划词动作条里的一个动作" },
  example: "a clipboard action that joins lines",
  testScript: "fuyu-plugin test",
  drop: ISLAND_FILES,
  overlay: overlay("clipboard-action"),
  fuyu: () => ({
    categories: ["utilities"],
    host: "dist/host.js",
    inject: { optional: ["clipboard.actions", "clipboard/v1"] },
  }),
  readme: {
    intro: "Copy text with line breaks, open the clipboard panel and press Ctrl/⌘+K: Join lines puts the text back on one line and copies it. Selected text gets the same action in the selection bar, where the result shows below it.",
    rows: [
      HOST_ROW("Registers the action inside `ctx.inject([\"clipboard.actions\"], ...)`, so the plugin still starts when the clipboard feature is off"),
      "| `src/joinLines.ts` | the plugin host | The action: which items it is offered for (`match`) and what it does (`run`) |",
    ],
    notes: [TEST_NOTE("runs the action on both surfaces with a fake clipboard")],
  },
};

const desktopWidget = {
  summary: { en: "A widget on the desktop, with the weather when a weather plugin is there", "zh-CN": "桌面上的一个组件，有天气插件时带上天气" },
  example: "a desktop clock widget",
  engines: ">=0.3.17-beta.1",
  testScript: "tsc --noEmit",
  drop: ["src/host.ts", "src/settings.tsx", "src/text.ts", "src/timers.ts", "src/useTimers.ts", "tests/host.test.ts", "shots/sample.ts"],
  fuyu: () => ({
    kind: "desktop-widget",
    categories: ["information"],
    client: { island: "dist/island.js" },
    inject: { optional: [...DESKTOP_WIDGET_OPTIONAL_SERVICES] },
    slots: [...DESKTOP_WIDGET_SLOTS],
    desktopWidgets: { defaultSize: "m", resizable: true, supportsFrameless: true },
  }),
  readme: {
    intro: "Add it from Settings → Appearance → Desktop widgets.",
    rows: ["| `src/island.tsx` | the desktop canvas | A clock in the slot `desktop.widget/v1`, with the weather from `fuyu.weather/v1` when that service is there |"],
    notes: ["`npm test` type-checks the project; add tests under `tests/` once the plugin has a host part."],
  },
};

export const TEMPLATE_SPECS = Object.freeze({ island, command, "search-source": searchSource, "clipboard-action": clipboardAction, "desktop-widget": desktopWidget });
export const TEMPLATES = Object.freeze(Object.keys(TEMPLATE_SPECS));

export function templateSpec(template) {
  return TEMPLATE_SPECS[template] ?? island;
}
