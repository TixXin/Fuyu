import type { SplitMode } from "../../features/clipboard/splitText";

export type ClipboardQueueText = {
  label: string;
  title: (count: number) => string;
  grip: string;
  skip: (index: number) => string;
  piece: string;
  undo: string;
  clear: string;
  start: string;
  startHint: string;
  startHintMac: string;
  pasteAll: string;
  splitTitle: string;
  splitPattern: Record<"custom" | "regex", string>;
  modes: Record<SplitMode, string>;
  parts: (count: number) => string;
  more: (count: number) => string;
  none: string;
  badRegex: string;
  addParts: (count: number) => string;
  nextMode: string;
};

export const zhCN: ClipboardQueueText = {
  label: "粘贴队列",
  title: (count) => `粘贴队列 · ${count} 条`,
  grip: "拖动换顺序",
  skip: (index) => `跳过第 ${index} 条`,
  piece: "拆出",
  undo: "撤销",
  clear: "清空",
  start: "逐条粘贴",
  startHint: "先贴第一条，之后每次 Ctrl+V 贴下一条",
  startHintMac: "先贴第一条，之后每次 ⌘V 贴下一条",
  pasteAll: "全部粘贴",
  splitTitle: "拆分进队列",
  splitPattern: { custom: "输入分隔符", regex: "输入正则，比如 \\s*;\\s*" },
  modes: { lines: "按行", comma: "逗号", tab: "Tab", custom: "分隔符", regex: "正则" },
  parts: (count) => `拆成 ${count} 段`,
  more: (count) => `还有 ${count} 段放不下，最多 200 段`,
  none: "拆不出内容",
  badRegex: "正则写错了，或者能匹配空字符",
  addParts: (count) => `加进队列（${count} 段）`,
  nextMode: "换拆法",
};

export const en: ClipboardQueueText = {
  label: "Paste queue",
  title: (count) => `Paste queue · ${count}`,
  grip: "Drag to reorder",
  skip: (index) => `Skip item ${index}`,
  piece: "piece",
  undo: "Undo",
  clear: "Clear",
  start: "Paste in turn",
  startHint: "Pastes the first, then each Ctrl+V pastes the next",
  startHintMac: "Pastes the first, then each ⌘V pastes the next",
  pasteAll: "Paste all",
  splitTitle: "Split into the queue",
  splitPattern: { custom: "Type a separator", regex: "Type a regex, such as \\s*;\\s*" },
  modes: { lines: "Lines", comma: "Commas", tab: "Tabs", custom: "Separator", regex: "Regex" },
  parts: (count) => `${count} ${count === 1 ? "piece" : "pieces"}`,
  more: (count) => `${count} more don't fit; 200 at most`,
  none: "Nothing to split",
  badRegex: "The regex is wrong or matches empty text",
  addParts: (count) => `Queue ${count} ${count === 1 ? "piece" : "pieces"}`,
  nextMode: "next way",
};
