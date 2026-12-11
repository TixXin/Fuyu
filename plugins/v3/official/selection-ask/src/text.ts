import { currentLocale, onLocaleChange } from "./locale.ts";
import type { AskMode, AskProblem, SelectionSource } from "./model.ts";

const en = {
  title: "Ask AI about selection",
  idleHint: "Select text in any app, then press Ctrl+Alt+D (or run \"Ask AI about selection\" from the quick panel).",
  reading: "Reading the selected text…",
  asking: "Asking AI…",
  from: (app: string) => `From ${app}`,
  sources: { accessibility: "accessibility API", clipboard: "simulated copy" } as Record<SelectionSource, string>,
  truncated: "The selection was long; only the first 100,000 characters were sent.",
  modes: { explain: "Explain", translate: "Translate", summarize: "Summarize", custom: "Ask" } as Record<AskMode, string>,
  questionPlaceholder: "Ask something about this text…",
  send: "Ask",
  copy: "Copy answer",
  copied: "Copied",
  problems: {
    "no-selection": "No selected text was found. Select some text first; some apps only allow it while they are in front.",
    "not-granted": "This plugin is not allowed to read selected text yet. Open Settings → Plugins → Ask AI about selection and grant \"Selected text\".",
    "os-not-ready": "Fuyu needs the Accessibility permission (System Settings → Privacy & Security → Accessibility) to read selected text.",
    "no-service": "This version of Fuyu cannot read selected text yet. Update Fuyu and try again.",
    "ai-not-ready": "No AI service is set up. Choose one in Settings → AI services.",
    failed: "Something went wrong.",
  } as Record<AskProblem, string>,
};

type Text = typeof en;

const zh: Text = {
  title: "选中文字问 AI",
  idleHint: "在任意应用里选中文字，再按 Ctrl+Alt+D（或在快速面板运行「选中文字问 AI」）。",
  reading: "正在读取选中文字…",
  asking: "正在问 AI…",
  from: (app: string) => `来自 ${app}`,
  sources: { accessibility: "无障碍接口", clipboard: "模拟复制" },
  truncated: "选中的文字太长，只发送了前 100000 个字。",
  modes: { explain: "解释", translate: "翻译", summarize: "总结", custom: "提问" },
  questionPlaceholder: "就这段文字问点什么…",
  send: "提问",
  copy: "复制回答",
  copied: "已复制",
  problems: {
    "no-selection": "没有读到选中的文字。先选中文字；有的应用要在前台时才读得到。",
    "not-granted": "还没允许这个插件读取选中文字。打开 设置 → 插件 → 选中文字问 AI，授权「选中文字」。",
    "os-not-ready": "浮屿需要辅助功能权限（系统设置 → 隐私与安全性 → 辅助功能）才能读取选中文字。",
    "no-service": "这个版本的浮屿还读不了选中文字，更新浮屿后再试。",
    "ai-not-ready": "还没设置 AI 服务，去 设置 → AI 服务 选一个。",
    failed: "出错了。",
  },
};

export const PAGE_TITLE = { "zh-CN": zh.title, en: en.title };

const pick = (): Text => (currentLocale() === "zh-CN" ? zh : en);

export let text = pick();

onLocaleChange(() => {
  text = pick();
});
