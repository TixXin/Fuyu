export interface ClipboardActionItem {
  id: string;
  kind: "text" | "image" | "files";
  text?: string;
  path?: string;
  files?: string[];
}

export interface ClipboardActionContext {
  item: ClipboardActionItem;
  locale: "zh" | "en";
  surface: "clipboard" | "selection";
}

export interface ClipboardActionSpec {
  id: string;
  label: { zh: string; en: string };
  note?: { zh: string; en: string };
  keywords?: string[];
  group?: "paste" | "entry" | "record";
  icon?: string;
  surfaces?: Array<"clipboard" | "selection">;
  kinds?: Array<"text" | "image" | "files">;
  match?(item: ClipboardActionItem): boolean;
  run(context: ClipboardActionContext): unknown;
}

export interface ClipboardActionsApi {
  register(spec: ClipboardActionSpec): () => void;
}

export const ACTION_ID = "join-lines";

export function joinLines(text: string): string {
  return text
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line !== "")
    .reduce((joined, line) => {
      if (joined === "") return line;
      if (joined.endsWith("-")) return joined.slice(0, -1) + line;
      const cjk = /[　-鿿＀-￯]$/.test(joined) && /^[　-鿿＀-￯]/.test(line);
      return cjk ? joined + line : `${joined} ${line}`;
    }, "");
}

export function joinLinesAction(copy: (text: string) => Promise<unknown>): ClipboardActionSpec {
  return {
    id: ACTION_ID,
    label: { zh: "合并成一行", en: "Join lines" },
    note: { zh: "去掉从 PDF 复制来的换行", en: "Removes the line breaks text copied from a PDF has" },
    keywords: ["join", "line", "pdf", "hebing", "合并", "换行"],
    icon: "wand",
    surfaces: ["clipboard", "selection"],
    match: (item) => item.kind === "text" && /\S\r?\n\s*\S/.test(item.text ?? ""),
    run: async ({ item, surface }) => {
      const text = joinLines(item.text ?? "");
      if (surface === "clipboard") await copy(text);
      return { text };
    },
  };
}
