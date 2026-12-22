export type SettingsTranslationText = {
  serviceTitle: string;
  targetTitle: string;
  target: string;
  targetWindow: string;
  targetIsland: string;
  targetHint: string;
  behaviorTitle: string;
  pasteOnOpen: string;
  pasteOnOpenHint: string;
  autoTranslate: string;
  autoTranslateHint: string;
  keepOpenWithContent: string;
  keepOpenWithContentHint: string;
  selectionShortcut: string;
  selectionShortcutHint: string;
  shortcutOff: string;
  setShortcut: string;
  turnOffShortcut: (action: string) => string;
  aiIntro: string;
  aiOffTitle: string;
  aiOffHint: string;
  aiLink: string;
  aiLinkUsing: (provider: string, model: string) => string;
  aiLinkNotSet: string;
  aiLinkOpen: string;
  overridesTitle: string;
  overridesFooter: string;
  overrideFollowDefault: string;
  overrideTranslate: string;
  overrideTranslateHint: string;
  overrideAsk: string;
  overrideAskHint: string;
  overrideVision: string;
  overrideVisionHint: string;
  overrideVisionEmpty: string;
  overrideModel: string;
  overrideModelPlaceholder: (model: string | null) => string;
  mcp: {
    title: string;
    hint: string;
    add: string;
    import: string;
    empty: string;
    imported: (added: number, skipped: number) => string;
    importedNone: string;
    enabledLabel: (name: string) => string;
    edit: string;
    remove: string;
    confirmRemove: string;
    usedBy: (count: number) => string;
    sources: { "claude-code": string; codex: string; cursor: string };
    editorTitle: string;
    name: string;
    transport: string;
    stdio: string;
    http: string;
    command: string;
    args: string;
    argsPlaceholder: string;
    cwd: string;
    url: string;
    env: string;
    headers: string;
    addField: string;
    fieldName: string;
    fieldValue: string;
    secret: string;
    secretStored: string;
    removeField: string;
    save: string;
    cancel: string;
    saved: string;
  };
};

export const zhCN: SettingsTranslationText = {
  serviceTitle: "默认服务",
  targetTitle: "打开位置",
  target: "翻译打开在",
  targetWindow: "独立窗口",
  targetIsland: "岛上页面",
  targetHint: "选岛上页面时，顶栏翻译按钮、快捷键和点击岛上的译文都会打开岛上的翻译页，独立窗口不再弹出。",
  behaviorTitle: "使用",
  pasteOnOpen: "打开时填入剪贴板",
  pasteOnOpenHint: "原文为空时，用最新一条文字剪贴板填上。已有内容不会被覆盖。",
  autoTranslate: "停稳后自动翻译",
  autoTranslateHint: "原文停止输入约半秒后自动翻译。未配置密钥时不发送。",
  keepOpenWithContent: "有翻译内容时不自动收起",
  keepOpenWithContentHint: "开启后，岛上翻译页只要还有原文或译文，鼠标移开或点岛外都不会自动收起；清空后恢复按「展开」里的收起规则生效。",
  selectionShortcut: "翻译选中文字",
  selectionShortcutHint: "在其他窗口选中文字后按下。会临时复制选中内容再还原剪贴板，不记入剪贴板历史。没有选中时翻译剪贴板里的文字，终端里只提示没选中。",
  shortcutOff: "未设置",
  setShortcut: "设置快捷键",
  turnOffShortcut: (action) => `关闭「${action}」的快捷键`,
  aiIntro: "快捷翻译、岛上快问、划词动作条、截图问 AI、剪贴板改写、快捷动作和插件，都用这里选的服务和模型。",
  aiOffTitle: "AI 服务已关闭",
  aiOffHint: "打开后才能选服务、填密钥，以及使用依赖 AI 的功能。",
  aiLink: "翻译用的 AI 服务",
  aiLinkUsing: (provider, model) => (model ? `现在用 ${provider} · ${model}` : `现在用 ${provider}`),
  aiLinkNotSet: "还没配置",
  aiLinkOpen: "去 AI 服务设置 ›",
  overridesTitle: "按用途指定",
  overridesFooter: "默认全部跟随上方默认服务；只列出已保存密钥（或在这台电脑上运行）的服务商。自定义接口共用同一个地址。",
  overrideFollowDefault: "跟随默认",
  overrideTranslate: "翻译",
  overrideTranslateHint: "快捷翻译、划词翻译、翻译小组件、截图翻译和宿主翻译调用",
  overrideAsk: "问答与改写",
  overrideAskHint: "岛上快问、划词 AI 动作、剪贴板 AI 改写、笔记生成标题和宿主问答调用",
  overrideVision: "看图",
  overrideVisionHint: "截图问 AI 和带图片提问；仅列已标为「这个模型能看图」的模型",
  overrideVisionEmpty: "暂无可用看图模型：先在上方为已配置服务商勾上「这个模型能看图」",
  overrideModel: "指定模型",
  overrideModelPlaceholder: (model) => (model ? `留空使用 ${model}` : "留空使用该服务商已存或默认模型"),
  mcp: {
    title: "MCP 服务器",
    hint: "插件可以调用这里配好的 MCP 服务器的工具。新加和导入的服务器默认没有插件能用，要在每个插件的详情里逐个打开；标成密钥的环境变量和请求头只存进系统凭据管理器。",
    add: "添加",
    import: "从 Claude Code / Codex / Cursor 导入",
    empty: "还没有 MCP 服务器。",
    imported: (added, skipped) => `导入了 ${added} 个（先关着，用前打开并在插件详情里授权）${skipped ? `，跳过 ${skipped} 个（重复或不支持）` : ""}。`,
    importedNone: "没在 Claude Code、Codex、Cursor 的配置里找到可导入的 MCP 服务器。",
    enabledLabel: (name) => `启用 ${name}`,
    edit: "编辑",
    remove: "删除",
    confirmRemove: "确认删除",
    usedBy: (count) => `${count} 个插件可用`,
    sources: { "claude-code": "来自 Claude Code", codex: "来自 Codex", cursor: "来自 Cursor" },
    editorTitle: "MCP 服务器",
    name: "名称",
    transport: "连接方式",
    stdio: "本机命令（stdio）",
    http: "网址（Streamable HTTP）",
    command: "命令",
    args: "参数",
    argsPlaceholder: "每行一个",
    cwd: "工作目录（可不填）",
    url: "地址",
    env: "环境变量",
    headers: "请求头",
    addField: "加一项",
    fieldName: "名称",
    fieldValue: "值",
    secret: "密钥",
    secretStored: "已保存，留空不改",
    removeField: "删掉这一项",
    save: "保存",
    cancel: "取消",
    saved: "已保存",
  },
};

export const en: SettingsTranslationText = {
  serviceTitle: "Default service",
  targetTitle: "Where it opens",
  target: "Open translation in",
  targetWindow: "Its own window",
  targetIsland: "An island page",
  targetHint: "With the island page, the header button, the shortcut and a click on the quick result open the translation page on the island instead of the window.",
  behaviorTitle: "Using it",
  pasteOnOpen: "Fill from the clipboard on open",
  pasteOnOpenHint: "When the source is empty, fill it from the latest clipboard text. Existing text is left as it is.",
  autoTranslate: "Translate after you pause",
  autoTranslateHint: "Translate about half a second after the source stops changing. Nothing is sent without an API key.",
  keepOpenWithContent: "Keep island open with content",
  keepOpenWithContentHint: "While the island translation page has source text or a translation, moving the pointer away or clicking outside will not close it; clearing restores the normal closing rule.",
  selectionShortcut: "Translate selected text",
  selectionShortcutHint: "Press it after selecting text in another window. The selection is copied and the clipboard is restored, and it is not added to clipboard history. With nothing selected, the clipboard text is translated, except in a terminal.",
  shortcutOff: "Not set",
  setShortcut: "Set shortcut",
  turnOffShortcut: (action) => `Turn off the shortcut for ${action}`,
  aiIntro: "Quick translation, quick ask, selection actions, Ask AI on screenshots, clipboard rewrite, actions and plugins all use the service and model chosen here.",
  aiOffTitle: "AI services is off",
  aiOffHint: "Turn it on to pick a service, enter keys and use features that rely on AI.",
  aiLink: "AI service for translation",
  aiLinkUsing: (provider, model) => (model ? `Using ${provider} · ${model}` : `Using ${provider}`),
  aiLinkNotSet: "Not set up yet",
  aiLinkOpen: "Open AI services ›",
  overridesTitle: "Override by purpose",
  overridesFooter: "All purposes follow the default service unless changed. Only providers with a saved key (or local loopback URL) appear here. Custom endpoint shares one URL.",
  overrideFollowDefault: "Follow default",
  overrideTranslate: "Translation",
  overrideTranslateHint: "Quick translation, selection translation, widget, screenshot translation and host calls",
  overrideAsk: "Ask and rewrite",
  overrideAskHint: "Quick ask, selection AI actions, clipboard rewrite, note title generation and host ask calls",
  overrideVision: "Vision",
  overrideVisionHint: "Ask AI on screenshots and image prompts; lists only models marked as able to see pictures",
  overrideVisionEmpty: "No vision models available yet: turn on 'This model can see pictures' above for a configured provider",
  overrideModel: "Model override",
  overrideModelPlaceholder: (model) => (model ? `Leave empty for ${model}` : "Leave empty for this provider's saved or default model"),
  mcp: {
    title: "MCP servers",
    hint: "Plugins can call the tools of the MCP servers set up here. A new or imported server is usable by no plugin until you switch it on in each plugin's details; environment variables and headers marked secret are kept only in the system credential store.",
    add: "Add",
    import: "Import from Claude Code / Codex / Cursor",
    empty: "No MCP servers yet.",
    imported: (added, skipped) => `Imported ${added} (off for now: turn them on and allow them in each plugin's details)${skipped ? `; skipped ${skipped} (duplicates or not supported)` : ""}.`,
    importedNone: "Found no MCP servers to import in the Claude Code, Codex or Cursor settings.",
    enabledLabel: (name) => `Turn on ${name}`,
    edit: "Edit",
    remove: "Remove",
    confirmRemove: "Confirm remove",
    usedBy: (count) => (count === 1 ? "Used by 1 plugin" : `Used by ${count} plugins`),
    sources: { "claude-code": "From Claude Code", codex: "From Codex", cursor: "From Cursor" },
    editorTitle: "MCP server",
    name: "Name",
    transport: "Connection",
    stdio: "Local command (stdio)",
    http: "Address (Streamable HTTP)",
    command: "Command",
    args: "Arguments",
    argsPlaceholder: "One per line",
    cwd: "Working folder (optional)",
    url: "Address",
    env: "Environment variables",
    headers: "Headers",
    addField: "Add",
    fieldName: "Name",
    fieldValue: "Value",
    secret: "Secret",
    secretStored: "Saved; leave empty to keep",
    removeField: "Remove this entry",
    save: "Save",
    cancel: "Cancel",
    saved: "Saved",
  },
};
