import * as actions from "./clipboardActions.ts";
import * as queue from "./clipboardQueue.ts";
import * as manage from "./clipboardManage.ts";
import * as notice from "./clipboardNotice.ts";
import * as links from "./clipboardLinks.ts";
import * as previewWindow from "./clipboardPreview.ts";

export type ClipboardText = {
  title: string;
  window: { title: string; pin: string; unpin: string; close: string };
  manage: manage.ClipboardManageText;
  notice: notice.ClipboardNoticeText;
  links: links.ClipboardLinksText;
  previewWindow: previewWindow.ClipboardPreviewText;
  favoriteCount: (count: number) => string;
  expandShortcut: string;
  clear: string;
  confirmClear: string;
  clearHistory: string;
  segments: string;
  scrollTabsPrev: string;
  scrollTabsNext: string;
  all: string;
  favorites: string;
  searchPlaceholder: string;
  searchLabel: string;
  clearSearch: string;
  emptyAll: string;
  emptyFavorites: string;
  emptySearch: string;
  copyBack: string;
  filterByTag: (tag: string) => string;
  copyOcrText: string;
  readOcrText: string;
  popup: {
    title: string;
    search: string;
    hint: string;
    empty: string;
    quickPaste: (index: number) => string;
    tabs: Record<"history" | "snippets", string>;
    noSnippets: string;
    snippetHint: string;
    filters: string;
    paste: string;
    plain: string;
    pickSequence: string;
    cancel: string;
    noMatch: (query: string) => string;
    noMatchHint: string;
    snippetsLabel: string;
    dayGroups: Record<"today" | "yesterday" | "earlier", string>;
    screenshotSource: string;
    dragOut: string;
    storageRecovered: (file: string, restored: number) => string;
    storageDismiss: string;
    actions: actions.ClipboardActionsText;
    queue: queue.ClipboardQueueText;
    preview: {
      label: string;
      text: (chars: number) => string;
      image: (width: number, height: number, kilobytes: number) => string;
      files: (count: number) => string;
      masked: string;
      source: string;
      copiedAt: string;
      note: string;
      tags: string;
      ocr: string;
      readOcr: string;
      readingOcr: string;
      rereadOcr: string;
      copyOcr: string;
      copiedOcr: string;
      noOcr: string;
      none: string;
    };
  };
  copyAsFile: string;
  copyAsFileMac: string;
  copyPath: string;
  copy: string;
  copied: string;
  favorite: string;
  favoriteItem: string;
  unfavoriteItem: string;
  delete: string;
  deleteItem: string;
  notePlaceholder: string;
  noteInputLabel: string;
  saveNote: string;
  cancelEditNote: string;
  editNote: (note: string) => string;
  editNoteLabel: string;
  addNoteLabel: string;
  noteFallback: string;
  images: string;
  files: string;
  imageLabel: (width: number, height: number) => string;
  moreFiles: (count: number) => string;
  emptyHint: string;
  noteAction: string;
  confirmDelete: string;
  viewMenu: {
    label: string;
    short: string;
    secretsGroup: string;
    secrets: Record<"mask" | "skip" | "keep", string>;
    secretsShort: Record<"mask" | "skip" | "keep", string>;
    displayGroup: string;
    pinFavorites: string;
    layoutLabel: string;
    layout: Record<"standard" | "wide", string>;
  };
};

export const zhCN: ClipboardText = {
  title: "剪贴板历史",
  window: { title: "浮屿 - 剪贴板", pin: "固定窗口（失焦不隐藏，粘贴后不关闭）", unpin: "取消固定", close: "关闭" },
  manage: manage.zhCN,
  notice: notice.zhCN,
  links: links.zhCN,
  previewWindow: previewWindow.zhCN,
  favoriteCount: (count) => `${count} 条收藏`,
  expandShortcut: "打开剪贴板的快捷键",
  clear: "清空",
  confirmClear: "确认清空",
  clearHistory: "清空剪贴板历史",
  segments: "剪贴板栏目",
  scrollTabsPrev: "向左滚动栏目",
  scrollTabsNext: "向右滚动栏目",
  all: "全部",
  favorites: "收藏",
  searchPlaceholder: "搜索内容、备注或 #标签",
  searchLabel: "搜索剪贴板内容或备注",
  clearSearch: "清除搜索",
  emptyAll: "复制文本或图片后会出现在这里",
  emptyFavorites: "还没有收藏剪贴记录",
  emptySearch: "没有匹配的剪贴记录",
  copyBack: "复制回剪贴板",
  filterByTag: (tag) => `只看标签 #${tag}`,
  copyOcrText: "复制图片里识别出的文字",
  readOcrText: "离线识别并复制图片文字",
  popup: {
    title: "剪贴板",
    search: "搜索，拼音首字母也行；/ 筛选",
    hint: "Enter 粘贴 · Shift+Enter 纯文本 · Ctrl+点击 多选顺序粘贴 · Tab 常用语",
    empty: "还没有剪贴记录",
    quickPaste: (index) => `按 ${index} 粘贴`,
    tabs: { history: "历史", snippets: "常用语" },
    noSnippets: "还没有常用语，在 设置 → 剪贴板 里添加",
    snippetHint: "Enter 粘贴 · Tab 切换 · Esc 关闭",
    filters: "筛选剪贴记录",
    paste: "粘贴",
    plain: "纯文本",
    pickSequence: "点击 顺序粘贴",
    cancel: "取消",
    noMatch: (query) => `没有匹配「${query}」的记录`,
    noMatchHint: "搜内容、备注、来源程序、拼音首字母，或用 #标签、/app:程序名、/today、/img、/link",
    snippetsLabel: "常用语 · 粘贴时填好日期和剪贴板",
    dayGroups: { today: "今天", yesterday: "昨天", earlier: "更早" },
    screenshotSource: "截图",
    dragOut: "拖出去就是文件",
    storageRecovered: (file, restored) =>
      restored > 0 ? `历史数据库打不开，已改名保留为 ${file}；从旧备份恢复了 ${restored} 条` : `历史数据库打不开，已改名保留为 ${file}；没有旧备份可恢复，历史从空开始`,
    storageDismiss: "知道了",
    actions: actions.zhCN,
    queue: queue.zhCN,
    preview: {
      label: "选中这条的完整内容",
      text: (chars) => `文字 · ${chars} 字`,
      image: (width, height, kilobytes) => `图片 ${width}×${height} · ${kilobytes} KB`,
      files: (count) => `${count} 个文件`,
      masked: "疑似密钥，已打码；粘贴时是原文",
      source: "来源",
      copiedAt: "复制于",
      note: "备注",
      tags: "标签",
      ocr: "识别出的文字",
      readOcr: "离线识别文字",
      readingOcr: "正在离线识别…",
      rereadOcr: "重新识别",
      copyOcr: "复制文字",
      copiedOcr: "已复制",
      noOcr: "图片里没有识别到文字",
      none: "—",
    },
  },
  copyAsFile: "复制为文件（聊天软件、资源管理器里粘贴成文件）",
  copyAsFileMac: "复制为文件（聊天软件、访达里粘贴成文件）",
  copyPath: "复制图片路径（贴到 Claude Code 等终端里会当成图片）",
  copy: "复制",
  copied: "已复制",
  favorite: "收藏",
  favoriteItem: "收藏剪贴记录",
  unfavoriteItem: "取消收藏剪贴记录",
  delete: "删除",
  deleteItem: "删除剪贴记录",
  notePlaceholder: "备注这是什么，#词 是标签",
  noteInputLabel: "剪贴记录备注",
  saveNote: "保存备注",
  cancelEditNote: "取消编辑备注",
  editNote: (note) => `编辑备注：${note}`,
  editNoteLabel: "添加剪贴记录备注",
  addNoteLabel: "添加剪贴记录备注",
  noteFallback: "备注",
  images: "图片",
  files: "文件",
  imageLabel: (width, height) => `图片 ${width}×${height}`,
  moreFiles: (count) => `+${count} 个文件`,
  emptyHint: "复制的文字、图片和文件都会记在这里，点一条就复制回去。",
  noteAction: "写备注 / 标签",
  confirmDelete: "再点一次删除",
  viewMenu: {
    label: "显示与隐私",
    short: "显示",
    secretsGroup: "敏感信息",
    secrets: { mask: "自动遮罩", skip: "跳过不记录", keep: "原样保留" },
    secretsShort: { mask: "遮罩", skip: "跳过", keep: "原样" },
    displayGroup: "列表显示",
    pinFavorites: "收藏置顶优先",
    layoutLabel: "弹窗布局",
    layout: { standard: "标准", wide: "宽屏" },
  },
};

export const en: ClipboardText = {
  title: "Clipboard history",
  window: { title: "Fuyu - Clipboard", pin: "Pin the window (stays open on blur and after pasting)", unpin: "Unpin", close: "Close" },
  manage: manage.en,
  notice: notice.en,
  links: links.en,
  previewWindow: previewWindow.en,
  favoriteCount: (count) => (count === 1 ? "1 favorite" : `${count} favorites`),
  expandShortcut: "Shortcut that opens the clipboard",
  clear: "Clear",
  confirmClear: "Confirm clear",
  clearHistory: "Clear clipboard history",
  segments: "Clipboard tabs",
  scrollTabsPrev: "Scroll tabs left",
  scrollTabsNext: "Scroll tabs right",
  all: "All",
  favorites: "Starred",
  searchPlaceholder: "Search content, notes or #tags",
  searchLabel: "Search clipboard content or note",
  clearSearch: "Clear search",
  emptyAll: "Copied text and images show up here",
  emptyFavorites: "No starred entries yet",
  emptySearch: "No matching entries",
  copyBack: "Copy back to clipboard",
  filterByTag: (tag) => `Show only #${tag}`,
  copyOcrText: "Copy the text read in the image",
  readOcrText: "Read and copy text from image (offline)",
  popup: {
    title: "Clipboard",
    search: "Search, or / to filter",
    hint: "Enter paste · Shift+Enter plain · Ctrl+click picks a sequence · Tab snippets",
    empty: "Nothing copied yet",
    quickPaste: (index) => `Press ${index} to paste`,
    tabs: { history: "History", snippets: "Snippets" },
    noSnippets: "No snippets yet; add them in Settings → Clipboard",
    snippetHint: "Enter paste · Tab switch · Esc close",
    filters: "Filter clipboard entries",
    paste: "Paste",
    plain: "Plain text",
    pickSequence: "click: paste in order",
    cancel: "Cancel",
    noMatch: (query) => `Nothing matches “${query}”`,
    noMatchHint: "Search text, notes, the program, or #tags, /app:name, /today, /img, /link",
    snippetsLabel: "Snippets · dates and the clipboard filled in on paste",
    dayGroups: { today: "Today", yesterday: "Yesterday", earlier: "Earlier" },
    screenshotSource: "Screenshot",
    dragOut: "Drag out as a file",
    storageRecovered: (file, restored) =>
      restored > 0
        ? `The history database could not be opened. It was kept as ${file}, and ${restored} ${restored === 1 ? "entry was" : "entries were"} restored from the older backup.`
        : `The history database could not be opened. It was kept as ${file}; there was no older backup, so the history starts empty.`,
    storageDismiss: "Got it",
    actions: actions.en,
    queue: queue.en,
    preview: {
      label: "The picked entry in full",
      text: (chars) => `Text · ${chars} characters`,
      image: (width, height, kilobytes) => `Image ${width}×${height} · ${kilobytes} KB`,
      files: (count) => (count === 1 ? "1 file" : `${count} files`),
      masked: "Looks like a key, so it is masked; it pastes as it is",
      source: "From",
      copiedAt: "Copied",
      note: "Note",
      tags: "Tags",
      ocr: "Text in the image",
      readOcr: "Read text (offline)",
      readingOcr: "Reading text…",
      rereadOcr: "Read again",
      copyOcr: "Copy text",
      copiedOcr: "Copied",
      noOcr: "No text found in this image",
      none: "—",
    },
  },
  copyAsFile: "Copy as a file (chat apps and Explorer paste the file)",
  copyAsFileMac: "Copy as a file (chat apps and Finder paste the file)",
  copyPath: "Copy the image's path (Claude Code and other terminals take it as an image)",
  copy: "Copy",
  copied: "Copied",
  favorite: "Star",
  favoriteItem: "Star entry",
  unfavoriteItem: "Unstar entry",
  delete: "Delete",
  deleteItem: "Delete entry",
  notePlaceholder: "Note what this is; #word is a tag",
  noteInputLabel: "Clipboard entry note",
  saveNote: "Save note",
  cancelEditNote: "Cancel editing note",
  editNote: (note) => `Edit note: ${note}`,
  editNoteLabel: "Add note to clipboard entry",
  addNoteLabel: "Add note to clipboard entry",
  noteFallback: "Note",
  images: "Images",
  files: "Files",
  imageLabel: (width, height) => `Image ${width}×${height}`,
  moreFiles: (count) => `+${count} files`,
  emptyHint: "Text, images and files you copy are kept here; click one to copy it back.",
  noteAction: "Note / tags",
  confirmDelete: "Click again to delete",
  viewMenu: {
    label: "View and privacy",
    short: "View",
    secretsGroup: "Sensitive text",
    secrets: { mask: "Mask secrets", skip: "Skip secrets", keep: "Keep as is" },
    secretsShort: { mask: "Mask", skip: "Skip", keep: "Keep" },
    displayGroup: "Display",
    pinFavorites: "Pin favorites first",
    layoutLabel: "Window layout",
    layout: { standard: "Standard", wide: "Wide" },
  },
};
