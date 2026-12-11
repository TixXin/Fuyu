import { commandsV1, searchV1, type CommandActionResult, type CommandItem, type CommandView } from "@fuyu/plugin-services";
import { windowServices } from "../../../src/desktop/ui/features/plugin-kernel/services";

const label = (zh: string, en: string) => ({ "zh-CN": zh, en });
const PLUGIN = "@demo/views";

export const SOURCES = [
  { id: "commands", label: label("命令", "Commands"), icon: null, keyword: null, keywordTaken: false, order: 40, kind: "catalog" as const, lastError: null, lastMs: null },
];

const command = (id: string, zh: string, en: string, extra: Partial<CommandItem> = {}): CommandItem => ({
  pluginId: PLUGIN, pluginName: label("视图示例", "View demo"), id, title: label(zh, en), defaultKeybinding: null, keybinding: null, active: true, conflicts: [], mode: "view", ...extra,
});

const COMMANDS: CommandItem[] = [
  command("list", "列表视图", "List view", { fallback: true }),
  command("grid", "网格视图", "Grid view"),
  command("form", "表单视图", "Form view"),
  command("side", "带详情的列表", "List with details"),
];

const CATALOG = COMMANDS.map((item) => ({ source: "commands", id: `${PLUGIN}#${item.id}`, title: item.title["zh-CN"], subtitle: "视图示例", icon: "zap", keywords: [item.title.en] }));

const actions = (id: string) => [
  { id: "open", title: label("打开", "Open"), primary: true },
  { id: "details", title: label("查看详情", "Show details"), shortcut: "mod+d" },
  { id: "copy", title: label("复制名字", "Copy name"), shortcut: "mod+c", copy: `name:${id}` },
  { id: "delete", title: label("删除", "Delete"), style: "destructive" as const, confirm: { title: label("删掉这一项？", "Delete this one?"), message: label("删了就找不回来了。", "It cannot be undone.") } },
];

const longName = "一个特别特别长的条目名字，用来看窄窗口里会不会把右边的小字挤出去或者撑破整行";

function listView(query: string): CommandView {
  return {
    type: "list",
    navigationTitle: label("列表", "List"),
    searchBar: { placeholder: label("筛选条目", "Filter items") },
    sections: [
      { id: "recent", title: label("最近", "Recent"), items: [
        { id: "alpha", title: "Alpha", subtitle: "第一条", icon: "star", accessories: [{ text: label("3 天前", "3 days ago") }, { text: "OK", tone: "success" }], actions: actions("alpha") },
        { id: "beta", title: "Beta", subtitle: query ? `query:${query}` : "第二条", keywords: ["second"], accessories: [{ text: label("警告", "Warn"), tone: "warning" }], actions: actions("beta") },
      ] },
      { id: "more", title: label("更多", "More"), items: [
        { id: "long", title: longName, subtitle: longName, icon: "emoji:📌", accessories: [{ text: "很长很长的附件文字", tone: "danger" }, { text: "info", tone: "info" }], actions: actions("long") },
      ] },
    ],
  };
}

const sideView = (): CommandView => ({
  type: "list",
  showDetail: true,
  sections: [{ items: [
    { id: "one", title: longName, accessories: [{ text: "附件" }], detail: { markdown: "## 详情标题\n\n正文 **加粗** 和 `代码`。", metadata: [{ label: label("状态", "Status"), tags: [{ text: "进行中", tone: "info" }] }, { separator: true }, { label: label("链接", "Link"), link: { url: "https://example.com/a/very/long/path/that/should/wrap", text: "example.com" } }] } },
    { id: "two", title: "Two" },
  ] }],
});

const gridView = (): CommandView => ({
  type: "grid",
  columns: 4,
  aspect: "4/3",
  navigationTitle: label("网格", "Grid"),
  sections: [
    { title: label("颜色", "Colours"), items: [
      { id: "red", title: "Red", content: { color: "#e5484d" }, actions: [{ id: "pick", title: label("选这个", "Pick") }] },
      { id: "blue", title: "Blue", subtitle: "#3e63dd", content: { color: "#3e63dd" } },
      { id: "bad", title: "Bad colour", content: { color: "url(https://example.com/x.png)" } },
    ] },
    { title: label("表情", "Emoji"), items: [{ id: "pin", title: "Pin", content: "emoji:📌" }, { id: "zap", title: longName, content: "zap" }] },
  ],
});

const formView = (): CommandView => ({
  type: "form",
  navigationTitle: label("新建", "New item"),
  fields: [
    { id: "name", type: "text", title: label("名字", "Name"), required: true, placeholder: label("必填", "Required") },
    { id: "kind", type: "select", title: label("类型", "Kind"), options: [{ value: "a", title: label("甲", "A") }, { value: "b", title: label("乙", "B") }] },
    { id: "count", type: "number", title: label("数量", "Count") },
    { id: "note", type: "textarea", title: label("备注", "Note"), info: label("写什么都行", "Anything goes") },
    { id: "done", type: "checkbox", title: label("已完成", "Done") },
    { id: "day", type: "date", title: label("日期", "Date") },
  ],
  values: { count: 2 },
  submit: { title: label("保存", "Save"), action: "save" },
});

const detailView = (id: string): CommandView => ({
  type: "detail",
  navigationTitle: `详情 ${id}`,
  markdown: `### 条目 ${id}\n\n第一段`,
  metadata: [{ label: label("编号", "Id"), text: id }],
  actions: [{ id: "more", title: label("继续写", "Write more"), primary: true }],
});

export type ViewCall = { command: string; query: string; args: unknown; viewId?: string };
export const viewCalls: ViewCall[] = [];
export const actionCalls: { action: string; item: unknown; values: unknown; viewId: string }[] = [];
export const closed: string[] = [];
let next = 0;

const commands = windowServices.provide(commandsV1, {
  list: async () => ({ items: COMMANDS }),
  run: async () => null,
  setKeybinding: async () => ({ items: COMMANDS }),
  view: async ({ command: id, query = "", args, viewId }) => {
    viewCalls.push({ command: id, query, args, viewId });
    const made = viewId ?? `v${++next}`;
    const detailId = (args as { id?: string } | undefined)?.id;
    const view = id === "detail" && detailId ? detailView(detailId) : id === "grid" ? gridView() : id === "form" ? formView() : id === "side" ? sideView() : listView(query);
    return { viewId: made, view };
  },
  action: async ({ action, item, values, viewId }): Promise<CommandActionResult> => {
    actionCalls.push({ action, item, values, viewId });
    if (action === "details") return { push: { command: "detail", args: { id: (item as { id: string }).id } } };
    if (action === "more") {
      window.setTimeout(() => commands.emit("viewUpdated", { viewId, patch: { appendMarkdown: "\n\n流式追加的一段" } }), 30);
      return {};
    }
    if (action === "save") return { message: label(`已保存 ${String((values as { name?: unknown }).name)}`, "Saved") };
    return {};
  },
  closeView: async ({ viewId }) => {
    closed.push(viewId);
    return { closed: true };
  },
}, { owner: "commands" });

windowServices.provide(searchV1, {
  open: async () => ({ opened: true as const }),
  sources: async () => ({ sources: SOURCES }),
  catalog: async () => ({ sources: SOURCES, items: CATALOG }),
  query: async ({ seq }) => ({ seq, items: [], pending: [] }),
  run: async () => ({ keepOpen: false, message: null, page: null, copy: null }),
}, { owner: "search" });
