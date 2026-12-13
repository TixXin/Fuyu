export type SearchText = {
  title: string;
  placeholder: string;
  inputLabel: string;
  clear: string;
  results: string;
  recent: string;
  pinned: string;
  pinnedHint: (shortcutRange: string) => string;
  pin: string;
  unpin: string;
  pinFull: string;
  runAction: string;
  moveLeft: string;
  moveRight: string;
  menuLabel: string;
  idle: string;
  noResults: (text: string) => string;
  searching: string;
  hint: string;
  copied: string;
  failed: (message: string) => string;
  unavailable: string;
  scopedTo: (source: string) => string;
  fallbackHeading: string;
  fallbackEmptyHeading: string;
  fallbackBadge: string;
  fallbackWebTitle: (query: string) => string;
  fallbackWebSubtitle: string;
  fallbackAskTitle: (query: string) => string;
  fallbackAskSubtitle: string;
  fallbackMarketTitle: (query: string) => string;
  fallbackMarketSubtitle: string;
  fallbackCustomSubtitle: (query: string) => string;
  addFallback: string;
  removeFallback: string;
  fallbackAdded: (title: string) => string;
  fallbackRemoved: (title: string) => string;
  restoreFallbacks: string;
  fallbackRestored: string;
  fallbackCommandSubtitle: (plugin: string, query: string) => string;
  view: SearchViewText;
};

export type SearchViewText = {
  back: string;
  filter: string;
  loading: string;
  failed: (message: string) => string;
  retry: string;
  empty: string;
  noMatch: (query: string) => string;
  tooDeep: string;
  required: (field: string) => string;
  actions: string;
  actionsHint: (key: string) => string;
  noActions: string;
  sendTo: string;
  sentTo: (title: string) => string;
  confirm: string;
  cancel: string;
  hint: string;
  submitHint: (key: string) => string;
};

export const zhCN: SearchText = {
  title: "统一搜索",
  placeholder: "搜应用、文件、命令、剪贴板、待办，或算一算",
  inputLabel: "搜索",
  clear: "清空",
  results: "搜索结果",
  recent: "最近用过",
  pinned: "快捷固定",
  pinnedHint: (shortcutRange) => `${shortcutRange} 直达 · 拖拽重排`,
  pin: "固定到快捷栏",
  unpin: "取消固定",
  pinFull: "最多固定 9 项，请先取消一项",
  runAction: "执行",
  moveLeft: "左移",
  moveRight: "右移",
  menuLabel: "搜索项操作",
  idle: "输入几个字开始搜，拼音首字母也行",
  noResults: (text) => `没有找到「${text}」`,
  searching: "还在找…",
  hint: "↑↓ 选择 · 回车执行 · Esc 收起",
  copied: "已复制",
  failed: (message) => `没能执行：${message}`,
  unavailable: "插件宿主还没连上，暂时搜不了",
  scopedTo: (source) => `只搜${source}`,
  fallbackHeading: "使用以下方式继续",
  fallbackEmptyHeading: "兜底搜索",
  fallbackBadge: "兜底",
  fallbackWebTitle: (query) => `网页搜索「${query}」`,
  fallbackWebSubtitle: "在默认浏览器打开搜索结果",
  fallbackAskTitle: (query) => `交给岛上快问「${query}」`,
  fallbackAskSubtitle: "直接发给岛上快问回答",
  fallbackMarketTitle: (query) => `在插件市场搜「${query}」`,
  fallbackMarketSubtitle: "打开插件市场查找相关插件",
  fallbackCustomSubtitle: (query) => `使用「${query}」执行`,
  addFallback: "加入兜底项",
  removeFallback: "移出兜底项",
  fallbackAdded: (title) => `已将「${title}」加入兜底搜索`,
  fallbackRemoved: (title) => `已将「${title}」移出兜底搜索`,
  restoreFallbacks: "恢复默认兜底项",
  fallbackRestored: "已恢复默认兜底搜索项",
  fallbackCommandSubtitle: (plugin, query) => `${plugin} · 用「${query}」打开`,
  view: {
    back: "返回",
    filter: "筛选…",
    loading: "正在加载…",
    failed: (message) => `没打开：${message}`,
    retry: "重试",
    empty: "这里还没有内容",
    noMatch: (query) => `没有匹配「${query}」的条目`,
    tooDeep: "已经打开 8 层了，先返回再打开",
    required: (field) => `请先填写「${field}」`,
    actions: "动作",
    actionsHint: (key) => `${key} 动作`,
    noActions: "这里没有可用的动作",
    sendTo: "发送到…",
    sentTo: (title) => `已发送到「${title}」`,
    confirm: "确定",
    cancel: "取消",
    hint: "↑↓ 选择 · Enter 执行 · Esc 返回",
    submitHint: (key) => `${key} 提交`,
  },
};

export const en: SearchText = {
  title: "Search",
  placeholder: "Apps, files, commands, clipboard, to-dos, or a sum",
  inputLabel: "Search",
  clear: "Clear",
  results: "Results",
  recent: "Recently used",
  pinned: "Pinned",
  pinnedHint: (shortcutRange) => `${shortcutRange} to run · Drag to reorder`,
  pin: "Pin to quick bar",
  unpin: "Unpin",
  pinFull: "You can pin up to 9 items; unpin one first",
  runAction: "Run",
  moveLeft: "Move left",
  moveRight: "Move right",
  menuLabel: "Search item actions",
  idle: "Type a few letters; pinyin initials work too",
  noResults: (text) => `Nothing found for “${text}”`,
  searching: "Still looking…",
  hint: "↑↓ to pick · Enter to run · Esc to close",
  copied: "Copied",
  failed: (message) => `Could not run it: ${message}`,
  unavailable: "The plugin host is not connected yet",
  scopedTo: (source) => `Only ${source}`,
  fallbackHeading: "Use with",
  fallbackEmptyHeading: "Fallback search",
  fallbackBadge: "Fallback",
  fallbackWebTitle: (query) => `Search web for “${query}”`,
  fallbackWebSubtitle: "Open search results in your browser",
  fallbackAskTitle: (query) => `Ask Quick Ask “${query}”`,
  fallbackAskSubtitle: "Send directly to island Quick Ask",
  fallbackMarketTitle: (query) => `Search Plugin Market for “${query}”`,
  fallbackMarketSubtitle: "Open Plugin Market to find plugins",
  fallbackCustomSubtitle: (query) => `Run with “${query}”`,
  addFallback: "Add to fallbacks",
  removeFallback: "Remove from fallbacks",
  fallbackAdded: (title) => `Added “${title}” to fallbacks`,
  fallbackRemoved: (title) => `Removed “${title}” from fallbacks`,
  restoreFallbacks: "Restore default fallbacks",
  fallbackRestored: "Restored default fallbacks",
  fallbackCommandSubtitle: (plugin, query) => `${plugin} · Open with “${query}”`,
  view: {
    back: "Back",
    filter: "Filter…",
    loading: "Loading…",
    failed: (message) => `Could not open it: ${message}`,
    retry: "Retry",
    empty: "Nothing here yet",
    noMatch: (query) => `Nothing matches “${query}”`,
    tooDeep: "8 levels are open already; go back first",
    required: (field) => `Fill in “${field}” first`,
    actions: "Actions",
    actionsHint: (key) => `${key} Actions`,
    noActions: "No actions here",
    sendTo: "Send to…",
    sentTo: (title) => `Sent to “${title}”`,
    confirm: "Confirm",
    cancel: "Cancel",
    hint: "↑↓ to pick · Enter to run · Esc to go back",
    submitHint: (key) => `${key} to submit`,
  },
};
