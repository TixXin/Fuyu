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
};

export type AiText = {
  local: string;
  cloud: string;
  localHint: string;
  cloudHint: string;
  ask: AiAskText;
};

export const zhCN: AiText = {
  local: "本地",
  cloud: "云端",
  localHint: "用的是这台电脑上的模型，问题不离开本机",
  cloudHint: "问题会发给翻译设置里配置的云端服务",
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
    notConfigured: "还没配置模型：在翻译设置里填好服务和密钥，或者检测本机模型",
    openSettings: "去翻译设置",
    aiOff: "快捷翻译插件关着，快问要用它的模型",
    turnsTrimmed: "对话太长，最早的几轮没有发给模型",
    voice: "语音提问",
    voiceStop: "说完了",
    listening: "正在听，说完点一下",
    transcribing: "正在识别…",
    heardNothing: "没听清，再说一次",
  },
};

export const en: AiText = {
  local: "Local",
  cloud: "Cloud",
  localHint: "Uses a model on this computer; the question stays here",
  cloudHint: "The question goes to the cloud service set in Translation settings",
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
    notConfigured: "No model yet: set a service and key in Translation settings, or detect a local model",
    openSettings: "Translation settings",
    aiOff: "Quick ask uses the Quick translation plugin's model, which is off",
    turnsTrimmed: "The chat is long, so its first turns were not sent",
    voice: "Ask by voice",
    voiceStop: "Done",
    listening: "Listening, tap when done",
    transcribing: "Recognizing…",
    heardNothing: "Didn't catch that, try again",
  },
};
