export type AiAskText = {
  title: string;
  placeholder: string;
  followUp: string;
  inputLabel: string;
  send: string;
  restart: string;
  answer: string;
  thinking: string;
  hint: string;
  saveTodo: string;
  saveNote: string;
  copy: string;
  savedTodo: string;
  savedNote: string;
  copied: string;
  todosOff: string;
  notConfigured: string;
  openSettings: string;
  aiOff: string;
  turnsTrimmed: string;
  voice: string;
  voiceStop: string;
  listening: string;
  transcribing: string;
  heardNothing: string;
  queuePlaceholder: string;
  queueSend: string;
  queuedTag: string;
  queueFull: string;
  tooLong: (limit: number) => string;
  passage: (count: number) => string;
  passageRemove: string;
  editQueued: string;
  cancelQueued: string;
  sendQueued: string;
  editQuestion: string;
  resend: string;
  save: string;
  cancel: string;
};

export type AiActionsText = {
  title: string;
  selected: string;
  nothingSelected: string;
  selectionUnsaved: string;
  actionsLabel: string;
  translate: string;
  explain: string;
  summarize: string;
  rewrite: string;
  todo: string;
  search: string;
  ask: string;
  result: string;
  working: string;
  copy: string;
  copied: string;
  savedTodo: string;
  todosOff: string;
  done: string;
  pluginFailed: string;
  translationOff: string;
  cut: (limit: number) => string;
  setupHint: string;
  hint: string;
};

export type AiText = {
  local: string;
  cloud: string;
  localHint: string;
  cloudHint: string;
  ask: AiAskText;
  actions: AiActionsText;
};

export const zhCN: AiText = {
  local: "本地",
  cloud: "云端",
  localHint: "用的是这台电脑上的模型，问题不离开本机",
  cloudHint: "问题会发给「AI 服务」里配置的云端服务",
  ask: {
    title: "快问",
    placeholder: "问点什么，回车发送",
    followUp: "接着问，回车发送",
    inputLabel: "问题",
    send: "发送",
    restart: "重新开始",
    answer: "回答",
    thinking: "正在想…",
    hint: "Esc 收起，收起后对话清空",
    saveTodo: "存为待办",
    saveNote: "存为今日笔记",
    copy: "复制",
    savedTodo: "已存为待办",
    savedNote: "已存进今日笔记",
    copied: "已复制",
    todosOff: "待办插件关着，存不了",
    notConfigured: "还没配置模型：在「设置 → AI 服务」里填好服务和密钥，或者检测本机模型",
    openSettings: "去 AI 服务设置",
    aiOff: "AI 服务当前不可用，请检查是否已启用",
    turnsTrimmed: "对话太长，最早的几轮没有发给模型",
    voice: "语音提问",
    voiceStop: "说完了",
    listening: "正在听，说完点一下",
    transcribing: "正在识别…",
    heardNothing: "没听清，再说一次",
    queuePlaceholder: "回答中，回车加入追问队列",
    queueSend: "加入追问队列",
    queuedTag: "排队中",
    queueFull: "追问队列已满",
    tooLong: (limit) => `最多 ${limit} 字，删短一点再发`,
    passage: (count) => (count > 0 ? `选文太长，只带上前 ${count} 字；直接发送，或在上面写问题` : "问题已经写满，选文带不上；缩短问题才能带上选文"),
    passageRemove: "不带这段选文",
    editQueued: "编辑排队追问",
    cancelQueued: "取消排队",
    sendQueued: "立即发送",
    editQuestion: "编辑并重发",
    resend: "重发",
    save: "保存",
    cancel: "取消",
  },
  actions: {
    title: "划词",
    selected: "选中的文字",
    nothingSelected: "没取到选中的文字：先在别的应用里选中一段，再按快捷键",
    selectionUnsaved: "没有取选中的文字：会弄丢剪贴板里的内容",
    actionsLabel: "对选中的文字",
    translate: "翻译",
    explain: "解释",
    summarize: "总结",
    rewrite: "改写",
    todo: "存为待办",
    search: "搜索",
    ask: "问 AI",
    result: "结果",
    working: "正在处理…",
    copy: "复制",
    copied: "已复制",
    savedTodo: "已存为待办",
    todosOff: "待办插件关着，存不了",
    done: "已完成",
    pluginFailed: "这个动作没做成",
    translationOff: "AI 服务当前不可用",
    cut: (limit) => `文字太长，只处理了前 ${limit} 字`,
    setupHint: "在「设置 → AI 服务」里配好模型后，可以解释、总结、改写",
    hint: "数字键选动作，Esc 收起",
  },
};

export const en: AiText = {
  local: "Local",
  cloud: "Cloud",
  localHint: "Uses a model on this computer; the question stays here",
  cloudHint: "The question goes to the cloud service set in AI services",
  ask: {
    title: "Quick ask",
    placeholder: "Ask anything, Enter to send",
    followUp: "Ask a follow-up, Enter to send",
    inputLabel: "Question",
    send: "Send",
    restart: "Start over",
    answer: "Answer",
    thinking: "Thinking…",
    hint: "Esc collapses; the chat is cleared then",
    saveTodo: "Save as to-do",
    saveNote: "Add to today's note",
    copy: "Copy",
    savedTodo: "Saved as a to-do",
    savedNote: "Added to today's note",
    copied: "Copied",
    todosOff: "The To-dos plugin is off, so this can't be saved",
    notConfigured: "No model yet: set a service and key in Settings → AI services, or detect a local model",
    openSettings: "Open AI services",
    aiOff: "AI services is unavailable; check that it is turned on",
    turnsTrimmed: "The chat is long, so its first turns were not sent",
    voice: "Ask by voice",
    voiceStop: "Done",
    listening: "Listening, tap when done",
    transcribing: "Recognizing…",
    heardNothing: "Didn't catch that, try again",
    queuePlaceholder: "Replying… Enter to queue a follow-up",
    queueSend: "Queue follow-up",
    queuedTag: "Queued",
    queueFull: "Follow-up queue is full",
    tooLong: (limit) => `At most ${limit} characters; shorten it and send again`,
    passage: (count) => (count > 0 ? `The selected text is too long, so only its first ${count} characters go along; send as is, or type a question above` : "The question leaves no room for the selected text; shorten the question to send it along"),
    passageRemove: "Leave the selected text out",
    editQueued: "Edit queued follow-up",
    cancelQueued: "Remove from queue",
    sendQueued: "Send now",
    editQuestion: "Edit and resend",
    resend: "Resend",
    save: "Save",
    cancel: "Cancel",
  },
  actions: {
    title: "Selection",
    selected: "Selected text",
    nothingSelected: "No text was selected: select some in another app, then press the shortcut",
    selectionUnsaved: "Selection not read: what's on your clipboard would be lost",
    actionsLabel: "Do with the selection",
    translate: "Translate",
    explain: "Explain",
    summarize: "Summarize",
    rewrite: "Rewrite",
    todo: "Save as to-do",
    search: "Search",
    ask: "Ask AI",
    result: "Result",
    working: "Working…",
    copy: "Copy",
    copied: "Copied",
    savedTodo: "Saved as a to-do",
    todosOff: "The To-dos plugin is off, so this can't be saved",
    done: "Done",
    pluginFailed: "That action didn't work",
    translationOff: "AI services is unavailable",
    cut: (limit) => `The text is long, so only its first ${limit} characters were used`,
    setupHint: "Set up a model in Settings → AI services to explain, summarize and rewrite",
    hint: "Number keys pick an action, Esc collapses",
  },
};
