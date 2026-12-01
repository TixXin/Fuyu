export type SearchText = {
  title: string;
  placeholder: string;
  inputLabel: string;
  clear: string;
  results: string;
  recent: string;
  idle: string;
  noResults: (text: string) => string;
  searching: string;
  hint: string;
  copied: string;
  failed: (message: string) => string;
  unavailable: string;
  scopedTo: (source: string) => string;
};

export const zhCN: SearchText = {
  title: "统一搜索",
  placeholder: "搜应用、文件、命令、剪贴板、待办，或算一算",
  inputLabel: "搜索",
  clear: "清空",
  results: "搜索结果",
  recent: "最近用过",
  idle: "输入几个字开始搜，拼音首字母也行",
  noResults: (text) => `没有找到「${text}」`,
  searching: "还在找…",
  hint: "↑↓ 选择 · 回车执行 · Esc 收起",
  copied: "已复制",
  failed: (message) => `没能执行：${message}`,
  unavailable: "插件宿主还没连上，暂时搜不了",
  scopedTo: (source) => `只搜${source}`,
};

export const en: SearchText = {
  title: "Search",
  placeholder: "Apps, files, commands, clipboard, to-dos, or a sum",
  inputLabel: "Search",
  clear: "Clear",
  results: "Results",
  recent: "Recently used",
  idle: "Type a few letters; pinyin initials work too",
  noResults: (text) => `Nothing found for “${text}”`,
  searching: "Still looking…",
  hint: "↑↓ to pick · Enter to run · Esc to close",
  copied: "Copied",
  failed: (message) => `Could not run it: ${message}`,
  unavailable: "The plugin host is not connected yet",
  scopedTo: (source) => `Only ${source}`,
};
