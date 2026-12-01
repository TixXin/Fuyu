import { currentLocale, onLocaleChange } from "./locale.ts";

const en = {
  title: "App launcher",
  searchPlaceholder: "Search apps or initials…",
  clearSearch: "Clear search",
  recentHeading: "Recent",
  typeToSearch: "Type a few letters to find an app.",
  emptySearch: "No matching apps.",
  emptyApps: "No apps found. Check the folders in the settings, then rescan.",
  launchCount: (count: number) => `${count}×`,
  contentTitle: "Content",
  emptyView: "With an empty search, show",
  emptyRecent: "Recent apps",
  emptyAll: "All apps",
  recentShown: "Recent apps to show",
  recordRecent: "Remember the apps I open and put them first",
  historyLimit: "Remember up to",
  historyItems: (count: number) => `${count}`,
  clearRecent: "Clear recent history",
  clearedDone: "Recent history cleared.",
  displayTitle: "Display",
  showFolder: "Show each app's folder",
  showCount: "Show how many times each app was opened",
  autoCollapse: "Collapse the island after opening an app",
  scanTitle: "Scanning",
  scanSummary: (total: number, excluded: number) =>
    excluded > 0 ? `${total} apps found, ${excluded} excluded.` : `${total} apps found.`,
  rescan: "Rescan now",
  rescanDone: (total: number) => `Rescanned: ${total} apps found.`,
  rescanEvery: "Rescan automatically",
  rescanMinutes: (minutes: number) => (minutes >= 60 ? `Every ${minutes / 60} h` : `Every ${minutes} min`),
  rescanNever: "Never",
  extraDirsTitle: "Extra folders",
  extraDirsHint: "Apps and shortcuts in these folders are listed too (up to 3 levels deep).",
  extraDirPlaceholder: "Full folder path",
  add: "Add",
  remove: "Remove",
  dirMissing: "That folder does not exist.",
  excludedTitle: "Excluded apps",
  excludedHint: "Excluded apps never show up in the launcher.",
  excludeSearch: "Search an app to exclude",
  exclude: "Exclude",
  restore: "Restore",
  noExcluded: "No excluded apps.",
};

type Text = typeof en;

const zh: Text = {
  title: "应用启动台",
  searchPlaceholder: "搜索应用或首字母缩写…",
  clearSearch: "清空搜索",
  recentHeading: "最近使用",
  typeToSearch: "输入几个字母找应用。",
  emptySearch: "没有匹配的应用。",
  emptyApps: "没找到应用。在设置里看看扫描的文件夹，再重新扫描。",
  launchCount: (count: number) => `${count} 次`,
  contentTitle: "内容",
  emptyView: "搜索框为空时显示",
  emptyRecent: "最近使用",
  emptyAll: "全部应用",
  recentShown: "最近使用显示几个",
  recordRecent: "记住打开过的应用，排在前面",
  historyLimit: "最多记住",
  historyItems: (count: number) => `${count} 个`,
  clearRecent: "清空最近启动记录",
  clearedDone: "已清空最近启动记录。",
  displayTitle: "显示",
  showFolder: "显示应用所在的文件夹",
  showCount: "显示打开过几次",
  autoCollapse: "打开应用后收起岛",
  scanTitle: "扫描",
  scanSummary: (total: number, excluded: number) =>
    excluded > 0 ? `找到 ${total} 个应用，排除了 ${excluded} 个。` : `找到 ${total} 个应用。`,
  rescan: "重新扫描",
  rescanDone: (total: number) => `已重新扫描，找到 ${total} 个应用。`,
  rescanEvery: "自动重新扫描",
  rescanMinutes: (minutes: number) => (minutes >= 60 ? `每 ${minutes / 60} 小时` : `每 ${minutes} 分钟`),
  rescanNever: "不自动",
  extraDirsTitle: "额外扫描的文件夹",
  extraDirsHint: "这些文件夹里的应用和快捷方式也会列出来（最多往下找 3 层）。",
  extraDirPlaceholder: "文件夹的完整路径",
  add: "添加",
  remove: "移除",
  dirMissing: "这个文件夹不存在。",
  excludedTitle: "排除的应用",
  excludedHint: "排除的应用不会出现在启动台里。",
  excludeSearch: "搜索要排除的应用",
  exclude: "排除",
  restore: "恢复",
  noExcluded: "没有排除的应用。",
};

const pick = (): Text => (currentLocale() === "zh-CN" ? zh : en);

export let text = pick();

onLocaleChange(() => {
  text = pick();
});

export const PAGE_TITLE = { "zh-CN": zh.title, en: en.title };
