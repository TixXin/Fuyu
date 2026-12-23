export type TranslatorText = {
  label: string;
  title: string;
  subtitle: string;
  settings: string;
  serviceSettings: string;
  closeLabel: string;
  credentialHint: string;
  credentialHintMac: string;
  provider: string;
  providers: {
    deepseek: string;
    volcengine: string;
    dashscope: string;
    moonshot: string;
    siliconflow: string;
    openai: string;
    custom: string;
  };
  baseUrl: string;
  baseUrlHint: string;
  model: string;
  modelDefault: (model: string) => string;
  modelRequired: string;
  fetchModels: string;
  fetchingModels: string;
  remoteModelsFound: (count: number) => string;
  remoteModelsEmpty: string;
  remoteModelsPick: string;
  localModels: string;
  localModelsHint: string;
  localDetect: string;
  localDetecting: string;
  localNone: string;
  localFound: (count: number) => string;
  localPick: string;
  modelImages: string;
  modelImagesHint: string;
  reasoningEffort: string;
  reasoningEffortHint: string;
  reasoningEffortFailed: (error: string) => string;
  reasoningEfforts: {
    default: string;
    none: string;
    low: string;
    medium: string;
    high: string;
  };
  aiTitle: string;
  quickAsk: string;
  quickAskHint: (shortcut: string) => string;
  textActions: string;
  textActionsHint: (shortcut: string) => string;
  secret: string;
  replaceSecret: string;
  enterSecret: string;
  enterOptionalSecret: string;
  optionalLocalSecret: string;
  saveSecret: string;
  deleteSecret: string;
  testSecret: string;
  testingSecret: string;
  testOk: string;
  secretSaved: string;
  secretDeleted: string;
  shortcut: string;
  pressShortcut: string;
  shortcutHint: string;
  direction: string;
  sourceLanguage: string;
  targetLanguage: string;
  swapLanguages: string;
  autoTarget: string;
  languages: {
    zh: string;
    zht: string;
    en: string;
    ja: string;
    ko: string;
    fr: string;
    de: string;
    es: string;
    ru: string;
    pt: string;
    it: string;
    vi: string;
    th: string;
    ar: string;
  };
  auto: string;
  zhEn: string;
  enZh: string;
  chinese: string;
  english: string;
  bilingual: string;
  source: string;
  placeholder: string;
  paste: string;
  result: string;
  copy: string;
  copied: string;
  clearSource: string;
  loading: string;
  emptyResult: string;
  configureSecret: string;
  enterHint: string;
  translate: string;
  emptyClipboard: string;
  nothingToTranslate: string;
  selectionElevated: string;
  selectionUnsaved: string;
  panelPlaceholder: string;
  peekLabel: (text: string) => string;
  emptySource: string;
  tooLong: string;
  clipboard: (text: string) => string;
  dirAuto: string;
  dirZhEn: string;
  dirEnZh: string;
  autoHint: string;
  toEnglish: string;
  toChinese: string;
  charCount: (count: number) => string;
  noSecretTitle: (provider: string) => string;
  noSecretBody: string;
  noSecretBodyMac: string;
  openSettings: string;
  retry: string;
  customProfiles: {
    title: string;
    hint: string;
    namePlaceholder: string;
    saveCurrent: string;
    saved: string;
    duplicated: string;
    copySuffix: string;
    fallbackName: string;
    active: string;
    use: string;
    duplicate: string;
    remove: string;
    toggleLabel: (name: string) => string;
    empty: string;
  };
  providerSwitches: {
    title: string;
    hint: string;
    toggleLabel: (name: string) => string;
    keepOneHint: string;
  };
};

export const zhCN: TranslatorText = {
  label: "快捷翻译",
  title: "快捷翻译",
  subtitle: "中英互译",
  settings: "翻译设置",
  serviceSettings: "AI 服务设置",
  closeLabel: "关闭翻译窗口",
  credentialHint: "密钥只保存在本机 Windows 凭据管理器，每个服务分开保存",
  credentialHintMac: "密钥只保存在本机的钥匙串里，每个服务分开保存",
  provider: "服务商",
  providers: {
    deepseek: "DeepSeek",
    volcengine: "火山方舟",
    dashscope: "通义千问",
    moonshot: "Kimi",
    siliconflow: "硅基流动",
    openai: "OpenAI",
    custom: "自定义（OpenAI 兼容）",
  },
  baseUrl: "接口地址",
  baseUrlHint: "OpenAI 兼容接口的地址，例如 https://example.com/v1；本机服务可用 http://localhost",
  model: "模型",
  modelDefault: (model) => `留空使用 ${model}`,
  modelRequired: "填写服务商提供的模型名称或接入点 ID",
  fetchModels: "拉取模型",
  fetchingModels: "拉取中…",
  remoteModelsFound: (count) => `已拉取 ${count} 个模型，可点选填入或手动输入`,
  remoteModelsEmpty: "接口没有返回可用模型，请手动填写模型名",
  remoteModelsPick: "选择已拉取的模型",
  localModels: "本机模型",
  localModelsHint: "检测这台电脑上运行的 Ollama 或 LM Studio，选一个模型后自动改用自定义接口并填好地址和模型",
  localDetect: "检测",
  localDetecting: "检测中…",
  localNone: "没找到在运行的 Ollama 或 LM Studio",
  localFound: (count) => `找到 ${count} 个模型，选一个填入`,
  localPick: "选择模型",
  modelImages: "这个模型能看图",
  modelImagesHint: "勾上后，截图问 AI 会把截图本身发给它；不勾时只发本机识别出的文字。只对现在这个服务和模型生效，换了模型要重新勾",
  reasoningEffort: "思考深度",
  reasoningEffortHint: "默认不发送该参数以兼容全部接口；若使用 Qwen3.5、Gemma 4 等默认思考的本地或云端模型，可设为「关闭」加快响应。不认识这个参数的接口会报错。只对现在这个服务和模型生效，换了模型要重新选",
  reasoningEffortFailed: (error) => `${error} 这次请求带了「思考深度」，接口不认识它时会报错：调回「默认（不发送）」再试。`,
  reasoningEfforts: {
    default: "默认（不发送）",
    none: "关闭",
    low: "低",
    medium: "中",
    high: "高",
  },
  aiTitle: "用到 AI 的功能",
  quickAsk: "岛上快问",
  quickAskHint: (shortcut) => `按 ${shortcut} 在岛上问 AI，用上面配置的模型，可以追问、存为待办或笔记；收起后对话清空。快捷键在「快捷键」页可以改`,
  textActions: "划词动作条",
  textActionsHint: (shortcut) => `在任意应用里选中文字后按 ${shortcut}，岛上列出翻译、解释、总结、改写、存为待办、搜索等动作；解释、总结、改写用上面配置的模型。和「翻译选中文字」的快捷键分开，快捷键在「快捷键」页可以改`,
  secret: "API 密钥",
  replaceSecret: "输入新密钥以替换",
  enterSecret: "输入 API 密钥",
  enterOptionalSecret: "本机服务可留空",
  optionalLocalSecret: "本机服务无需密钥；若开启了鉴权也可保存",
  saveSecret: "保存密钥",
  deleteSecret: "删除已保存密钥",
  testSecret: "测试连接",
  testingSecret: "测试中…",
  testOk: "连接正常",
  secretSaved: "新密钥已保存",
  secretDeleted: "密钥已删除",
  shortcut: "全局快捷键",
  pressShortcut: "请按下组合键…",
  shortcutHint: "点击输入框，再按新的组合键",
  direction: "翻译方向",
  sourceLanguage: "源语言",
  targetLanguage: "目标语言",
  swapLanguages: "互换语言",
  autoTarget: "自动（中英）",
  languages: {
    zh: "中文",
    zht: "繁体中文",
    en: "英语",
    ja: "日语",
    ko: "韩语",
    fr: "法语",
    de: "德语",
    es: "西班牙语",
    ru: "俄语",
    pt: "葡萄牙语",
    it: "意大利语",
    vi: "越南语",
    th: "泰语",
    ar: "阿拉伯语",
  },
  auto: "自动识别",
  zhEn: "中文 → 英文",
  enZh: "英文 → 中文",
  chinese: "中文",
  english: "English",
  bilingual: "中英互译",
  source: "原文",
  placeholder: "输入文本，或按 Tab 粘贴最新复制内容",
  paste: "粘贴最新剪贴板内容",
  result: "译文",
  copy: "复制译文",
  copied: "已复制",
  clearSource: "清空原文和译文",
  loading: "正在翻译…",
  emptyResult: "译文会显示在这里",
  configureSecret: "配置 AI 服务密钥",
  enterHint: "Enter 翻译 · Shift+Enter 换行",
  translate: "翻译",
  emptyClipboard: "剪贴板中没有可粘贴的文本。",
  nothingToTranslate: "没有可翻译的文字",
  selectionElevated: "那个窗口以管理员身份运行，读不到选中的文字",
  selectionUnsaved: "没有取选中的文字：会弄丢剪贴板里的内容",
  panelPlaceholder: "输入要翻译的文字，Enter 翻译",
  peekLabel: (text) => `译文：${text}`,
  emptySource: "请输入原文，或按 Tab 填入剪贴板内容。",
  tooLong: "单次最多翻译 5000 个字符。",
  clipboard: (text) => `剪贴板：${text}`,
  dirAuto: "自动",
  dirZhEn: "中 → 英",
  dirEnZh: "英 → 中",
  autoHint: "中文翻成英文，其他翻成中文",
  toEnglish: "翻成英文",
  toChinese: "翻成中文",
  charCount: (count) => `${count} 字`,
  noSecretTitle: (provider) => `还没有配置${provider}的密钥`,
  noSecretBody: "密钥保存在 Windows 凭据管理器里，只用来请求翻译。",
  noSecretBodyMac: "密钥保存在钥匙串里，只用来请求翻译。",
  openSettings: "去设置",
  retry: "重试",
  customProfiles: {
    title: "自定义端点配置",
    hint: "保存多份中转站或本地接口配置，支持一键复制快速改模型名、单条启停与切换",
    namePlaceholder: "配置名称（留空自动命名）",
    saveCurrent: "保存当前",
    saved: "配置已保存",
    duplicated: "已复制配置并切换",
    copySuffix: "副本",
    fallbackName: "自定义配置",
    active: "当前",
    use: "使用",
    duplicate: "复制",
    remove: "删除",
    toggleLabel: (name) => `启用配置 ${name}`,
    empty: "在上方填写自定义接口地址或模型后，点击「保存当前」即可保存多份配置",
  },
  providerSwitches: {
    title: "服务商快捷启停",
    hint: "停用的服务商将从上方下拉列表中隐藏，已存模型和密钥不受影响",
    toggleLabel: (name) => `启用服务商 ${name}`,
    keepOneHint: "至少保留一家已启用的服务商",
  },
};

export const en: TranslatorText = {
  label: "Quick translation",
  title: "Quick translation",
  subtitle: "Chinese / English",
  settings: "Translation settings",
  serviceSettings: "AI services settings",
  closeLabel: "Close translation window",
  credentialHint: "Keys are stored only in Windows Credential Manager on this PC, one per service",
  credentialHintMac: "Keys are stored only in this Mac's keychain, one per service",
  provider: "Provider",
  providers: {
    deepseek: "DeepSeek",
    volcengine: "Volcano Ark",
    dashscope: "Qwen (DashScope)",
    moonshot: "Kimi",
    siliconflow: "SiliconFlow",
    openai: "OpenAI",
    custom: "Custom (OpenAI-compatible)",
  },
  baseUrl: "Base URL",
  baseUrlHint: "Address of an OpenAI-compatible API, such as https://example.com/v1; local services may use http://localhost",
  model: "Model",
  modelDefault: (model) => `Leave empty for ${model}`,
  modelRequired: "Model name or endpoint ID from the provider",
  fetchModels: "Fetch models",
  fetchingModels: "Fetching…",
  remoteModelsFound: (count) => `Fetched ${count} ${count === 1 ? "model" : "models"}; pick one or enter manually`,
  remoteModelsEmpty: "No models returned by this endpoint; enter the model name manually",
  remoteModelsPick: "Pick a fetched model",
  localModels: "Local models",
  localModelsHint: "Look for Ollama or LM Studio running on this computer; pick a model to switch to the custom API with its address and model filled in",
  localDetect: "Detect",
  localDetecting: "Detecting…",
  localNone: "No running Ollama or LM Studio found",
  localFound: (count) => `Found ${count} ${count === 1 ? "model" : "models"}; pick one to fill in`,
  localPick: "Pick a model",
  modelImages: "This model can see pictures",
  modelImagesHint: "When on, screenshot ask AI sends the screenshot itself to this model; when off, only the text read on this computer is sent. Applies to this service and model only; turn it on again after changing the model",
  reasoningEffort: "Reasoning effort",
  reasoningEffortHint: "Not sent by default for full API compatibility; set to Off for reasoning models such as Qwen3.5 or Gemma 4 to answer faster. Services that don't know this parameter return an error. Applies only to this service and model; pick again after changing the model",
  reasoningEffortFailed: (error) => `${error} This request carried Reasoning effort, which services that don't know it reject: set it back to Default (not sent) and try again.`,
  reasoningEfforts: {
    default: "Default (not sent)",
    none: "Off",
    low: "Low",
    medium: "Medium",
    high: "High",
  },
  aiTitle: "Features that use AI",
  quickAsk: "Quick ask on the island",
  quickAskHint: (shortcut) => `Press ${shortcut} to ask AI on the island with the model above, follow up, or save the answer as a to-do or note; the chat is cleared when the island collapses. Change the shortcut on the Shortcuts page`,
  textActions: "Selection actions",
  textActionsHint: (shortcut) => `Select text in any app and press ${shortcut} for translate, explain, summarize, rewrite, save as to-do, search and more on the island; explain, summarize and rewrite use the model above. Separate from the Translate selection shortcut; change it on the Shortcuts page`,
  secret: "API key",
  replaceSecret: "Enter a new key to replace it",
  enterSecret: "Enter your API key",
  enterOptionalSecret: "Optional for local services",
  optionalLocalSecret: "Optional for local services; save one if auth is enabled",
  saveSecret: "Save key",
  deleteSecret: "Delete saved key",
  testSecret: "Test",
  testingSecret: "Testing…",
  testOk: "Connected",
  secretSaved: "New key saved",
  secretDeleted: "Key deleted",
  shortcut: "Global shortcut",
  pressShortcut: "Press a key combination…",
  shortcutHint: "Click the field, then press a new key combination",
  direction: "Direction",
  sourceLanguage: "Source language",
  targetLanguage: "Target language",
  swapLanguages: "Swap languages",
  autoTarget: "Auto (ZH/EN)",
  languages: {
    zh: "Chinese",
    zht: "Traditional Chinese",
    en: "English",
    ja: "Japanese",
    ko: "Korean",
    fr: "French",
    de: "German",
    es: "Spanish",
    ru: "Russian",
    pt: "Portuguese",
    it: "Italian",
    vi: "Vietnamese",
    th: "Thai",
    ar: "Arabic",
  },
  auto: "Auto-detect",
  zhEn: "Chinese → English",
  enZh: "English → Chinese",
  chinese: "Chinese",
  english: "English",
  bilingual: "Chinese / English",
  source: "Source",
  placeholder: "Enter text, or press Tab to paste the latest clipboard text",
  paste: "Paste latest clipboard text",
  result: "Translation",
  copy: "Copy translation",
  copied: "Copied",
  clearSource: "Clear source and translation",
  loading: "Translating…",
  emptyResult: "Your translation will appear here",
  configureSecret: "Set up an AI service",
  enterHint: "Enter to translate · Shift+Enter for a new line",
  translate: "Translate",
  emptyClipboard: "The clipboard has no text to paste.",
  nothingToTranslate: "Nothing to translate",
  selectionElevated: "That window runs as administrator, so its selected text can't be read",
  selectionUnsaved: "Selection not read: what's on your clipboard would be lost",
  panelPlaceholder: "Type text to translate; Enter translates",
  peekLabel: (text) => `Translation: ${text}`,
  emptySource: "Enter source text, or press Tab to paste from the clipboard.",
  tooLong: "Translate up to 5,000 characters at a time.",
  clipboard: (text) => `Clipboard: ${text}`,
  dirAuto: "Auto",
  dirZhEn: "ZH → EN",
  dirEnZh: "EN → ZH",
  autoHint: "Chinese into English, anything else into Chinese",
  toEnglish: "Into English",
  toChinese: "Into Chinese",
  charCount: (count) => `${count} chars`,
  noSecretTitle: (provider) => `No key for ${provider} yet`,
  noSecretBody: "The key is kept in Windows Credential Manager and only used for translation requests.",
  noSecretBodyMac: "The key is kept in the keychain and only used for translation requests.",
  openSettings: "Open settings",
  retry: "Retry",
  customProfiles: {
    title: "Custom endpoint profiles",
    hint: "Save multiple relay or local endpoint setups, duplicate with one click to tweak models, and toggle each profile on or off",
    namePlaceholder: "Profile name (optional)",
    saveCurrent: "Save current",
    saved: "Profile saved",
    duplicated: "Profile duplicated and applied",
    copySuffix: "Copy",
    fallbackName: "Custom profile",
    active: "Active",
    use: "Use",
    duplicate: "Duplicate",
    remove: "Delete",
    toggleLabel: (name) => `Enable profile ${name}`,
    empty: "Fill in a custom base URL or model above, then click Save current to store multiple profiles",
  },
  providerSwitches: {
    title: "Provider quick toggles",
    hint: "Disabled providers are hidden from the selector above while keeping their saved models and API keys",
    toggleLabel: (name) => `Enable provider ${name}`,
    keepOneHint: "Keep at least one provider enabled",
  },
};
