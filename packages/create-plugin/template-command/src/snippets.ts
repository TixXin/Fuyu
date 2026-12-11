import type { DetailView, FormView, ListView, ViewText } from "@fuyu/plugin-base";

export const COMMAND = "snippets";
export const TITLE = { "zh-CN": "{{displayNameZh}}", en: "{{displayNameEn}}" };

export const ACTIONS = { details: "details", add: "add", remove: "remove", save: "save" } as const;

export interface Snippet {
  id: string;
  title: string;
  text: string;
}

export const SAMPLES: readonly Snippet[] = [
  { id: "address", title: "Office address", text: "Floor 12, 88 Harbour Road" },
  { id: "thanks", title: "Thanks, will reply", text: "Thanks, got it. I'll get back to you by Friday." },
  { id: "meeting", title: "Weekly meeting link", text: "https://meet.example.com/weekly" },
];

const TEXT = {
  section: { "zh-CN": "短语", en: "Snippets" },
  search: { "zh-CN": "搜短语", en: "Search snippets" },
  copy: { "zh-CN": "复制", en: "Copy" },
  details: { "zh-CN": "看详情", en: "Show details" },
  add: { "zh-CN": "新建短语", en: "New snippet" },
  remove: { "zh-CN": "删除", en: "Delete" },
  removeAsk: { "zh-CN": "删除这条短语？", en: "Delete this snippet?" },
  empty: { "zh-CN": "还没有短语", en: "No snippets yet" },
  name: { "zh-CN": "名字", en: "Name" },
  content: { "zh-CN": "内容", en: "Text" },
  save: { "zh-CN": "保存", en: "Save" },
  saved: { "zh-CN": "已保存", en: "Saved" },
  removed: { "zh-CN": "已删除", en: "Deleted" },
  characters: { "zh-CN": "字数", en: "Characters" },
} satisfies Record<string, ViewText>;

export const MESSAGES = { saved: TEXT.saved, removed: TEXT.removed };

export function listView(snippets: readonly Snippet[]): ListView {
  return {
    type: "list",
    searchBar: { placeholder: TEXT.search },
    sections: [
      {
        id: "all",
        title: TEXT.section,
        items: snippets.map((snippet) => ({
          id: snippet.id,
          title: snippet.title,
          subtitle: snippet.text,
          icon: "notebook",
          actions: [
            { id: "copy", title: TEXT.copy, primary: true, copy: snippet.text },
            { id: ACTIONS.details, title: TEXT.details, shortcut: "mod+d" },
            { id: ACTIONS.add, title: TEXT.add, shortcut: "mod+n" },
            { id: ACTIONS.remove, title: TEXT.remove, style: "destructive", confirm: { title: TEXT.removeAsk } },
          ],
        })),
      },
    ],
    emptyView: { title: TEXT.empty, icon: "notebook" },
  };
}

export function detailView(snippet: Snippet): DetailView {
  return {
    type: "detail",
    navigationTitle: snippet.title,
    markdown: snippet.text,
    metadata: [{ label: TEXT.characters, text: String(snippet.text.length) }],
    actions: [{ id: "copy", title: TEXT.copy, primary: true, copy: snippet.text }],
  };
}

export function addForm(): FormView {
  return {
    type: "form",
    navigationTitle: TEXT.add,
    fields: [
      { id: "title", type: "text", title: TEXT.name, required: true },
      { id: "text", type: "textarea", title: TEXT.content, required: true },
    ],
    submit: { title: TEXT.save, action: ACTIONS.save },
  };
}

export function snippetFrom(values: Record<string, unknown>, taken: readonly Snippet[]): Snippet | null {
  const title = typeof values.title === "string" ? values.title.trim() : "";
  const text = typeof values.text === "string" ? values.text.trim() : "";
  if (!title || !text) return null;
  const base = title.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "") || "snippet";
  let id = base;
  for (let n = 2; taken.some((snippet) => snippet.id === id); n++) id = `${base}-${n}`;
  return { id, title, text };
}
