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
};

export const zhCN: SettingsTranslationText = {
  serviceTitle: "默认服务",
  targetTitle: "打开位置",
  target: "翻译打开在",
  targetWindow: "独立窗口",
  targetIsland: "岛内页面",
  targetHint: "选岛内页面时，顶栏翻译按钮、快捷键和点击岛上的译文都会打开岛屿里的翻译页；独立窗口不再弹出。",
  behaviorTitle: "使用",
  pasteOnOpen: "打开时填入剪贴板",
  pasteOnOpenHint: "原文为空时，用最新一条文字剪贴板填上。已有内容不会被覆盖。",
  autoTranslate: "停稳后自动翻译",
  autoTranslateHint: "原文停止输入约半秒后自动翻译。未配置密钥时不发送。",
  selectionShortcut: "翻译选中文字",
  selectionShortcutHint: "在其他窗口选中文字后按下。会临时复制选中内容再还原剪贴板，不记入剪贴板历史。没有选中时翻译剪贴板里的文字。",
  shortcutOff: "未设置",
  setShortcut: "设置快捷键",
  turnOffShortcut: (action) => `关闭「${action}」的快捷键`,
  aiIntro: "快捷翻译、岛上快问、划词动作条、截图问 AI、剪贴板改写、快捷动作和插件，都用这里选的服务和模型。",
  aiOffTitle: "快捷翻译关着",
  aiOffHint: "AI 服务现在由快捷翻译提供，打开后才能选服务、填密钥。",
  aiLink: "翻译用的 AI 服务",
  aiLinkUsing: (provider, model) => (model ? `现在用 ${provider} · ${model}` : `现在用 ${provider}`),
  aiLinkNotSet: "还没配置",
  aiLinkOpen: "去 AI 服务设置 ›",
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
  selectionShortcut: "Translate selected text",
  selectionShortcutHint: "Press it after selecting text in another window. The selection is copied and the clipboard is restored, and it is not added to clipboard history. With nothing selected, the clipboard text is translated.",
  shortcutOff: "Not set",
  setShortcut: "Set shortcut",
  turnOffShortcut: (action) => `Turn off the shortcut for ${action}`,
  aiIntro: "Quick translation, quick ask, selection actions, Ask AI on screenshots, clipboard rewrite, actions and plugins all use the service and model chosen here.",
  aiOffTitle: "Quick translation is off",
  aiOffHint: "AI services are provided by Quick translation for now. Turn it on to pick a service and enter keys.",
  aiLink: "AI service for translation",
  aiLinkUsing: (provider, model) => (model ? `Using ${provider} · ${model}` : `Using ${provider}`),
  aiLinkNotSet: "Not set up yet",
  aiLinkOpen: "Open AI services ›",
};
