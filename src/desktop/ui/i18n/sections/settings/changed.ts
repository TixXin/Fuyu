export type SettingsChangedText = {
  on: string;
  off: string;
  open: (count: number) => string;
  openHint: string;
  mark: string;
  intro: (count: number) => string;
  none: string;
  noneHint: string;
  current: (value: string) => string;
  original: (value: string) => string;
  differs: string;
  reset: string;
  resetOf: (title: string) => string;
  resetAll: string;
  resetAllConfirm: (count: number) => string;
  locate: string;
  locateOf: (title: string) => string;
  footer: string;
};

export const zhCN: SettingsChangedText = {
  on: "开",
  off: "关",
  open: (count) => `只看我改过的 ${count}`,
  openHint: "列出和默认值不一样的设置，可以逐条恢复",
  mark: "改过，和默认值不一样",
  intro: (count) => `有 ${count} 项和默认值不一样`,
  none: "都是默认值",
  noneHint: "改过的设置会列在这里，随时能恢复。",
  current: (value) => `现在：${value}`,
  original: (value) => `默认：${value}`,
  differs: "和默认的不一样",
  reset: "恢复默认",
  resetOf: (title) => `把「${title}」恢复成默认值`,
  resetAll: "全部恢复默认",
  resetAllConfirm: (count) => `恢复这 ${count} 项`,
  locate: "定位",
  locateOf: (title) => `去「${title}」所在的页面`,
  footer: "只列岛和各功能的通用设置。账号、待办内容、剪贴板记录、声音包、翻译服务这些单独保存的不在这里，恢复默认也不会动它们。",
};

export const en: SettingsChangedText = {
  on: "On",
  off: "Off",
  open: (count) => `Changed by me ${count}`,
  openHint: "List every setting that differs from its default, and put any of them back",
  mark: "Changed from the default",
  intro: (count) => `${count} ${count === 1 ? "setting differs" : "settings differ"} from the default`,
  none: "Everything is at its default",
  noneHint: "Settings you change are listed here, ready to be put back.",
  current: (value) => `Now: ${value}`,
  original: (value) => `Default: ${value}`,
  differs: "Differs from the default",
  reset: "Reset",
  resetOf: (title) => `Reset “${title}” to its default`,
  resetAll: "Reset all",
  resetAllConfirm: (count) => `Reset these ${count}`,
  locate: "Go to",
  locateOf: (title) => `Open the page with “${title}”`,
  footer: "Covers the general settings of the island and its features. Accounts, your to-dos, clipboard history, sound packs and translation services are kept separately: they are not listed and a reset leaves them alone.",
};
