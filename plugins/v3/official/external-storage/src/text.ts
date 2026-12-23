import type { SortBy } from "./config.ts";
import { currentLocale, type Locale } from "./locale.ts";
import type { PromptAnswer } from "./types.ts";

const zhCN = {
  isZh: true,
  title: "外部存储",
  promptTitle: (name: string) => `检测到外部存储 · ${name}`,
  promptBody: "是否读取其中的文件？",
  promptBanner: (name: string) => `已插入「${name}」，是否读取其中的文件？`,
  promptYes: "是",
  promptNo: "否",
  promptSnooze: "稍候提醒",
  emptyTitle: "未检测到外部存储",
  emptyBody: "插入 U 盘或移动硬盘后会自动显示在这里。",
  emptyFolder: "这个文件夹是空的。",
  cannotRead: (name: string) => `打不开「${name}」：可能已被删除、没有权限或磁盘无法读取。`,
  refresh: "刷新",
  settingsTip: "外部存储设置",
  eject: "安全弹出",
  ejecting: "正在弹出…",
  ejected: (name: string) => `已安全弹出「${name}」`,
  ejectBusy: (name: string) => `无法弹出「${name}」：仍有文件正在被占用`,
  ejectFailed: (name: string) => `弹出「${name}」失败`,
  goUp: "返回上级",
  open: "打开",
  reveal: "在文件夹中显示",
  rename: "重命名",
  copy: "复制",
  cut: "剪切",
  paste: "粘贴到此处",
  cancelClipboard: "取消",
  delete: "删除",
  confirmDelete: "确认删除",
  cancel: "取消",
  save: "确定",
  dragTip: "按住拖出到资源管理器或微信",
  sendToShelf: "加入文件中转",
  sentToShelf: (name: string) => `已将「${name}」加入文件中转`,
  copiedTip: (name: string) => `已复制「${name}」`,
  cutTip: (name: string) => `已剪切「${name}」`,
  pastedTip: (name: string) => `已粘贴「${name}」`,
  pastedPartly: (name: string, left: number) => `已粘贴「${name}」，原处还留着 ${left} 项：复制期间有改动，或没能核对。请看过再删。`,
  renamedTip: (name: string) => `已重命名为「${name}」`,
  deletedTip: (name: string) => `已删除「${name}」`,
  dragUnavailable: "当前未开启文件中转服务，无法直接拖出，可点「在文件夹中显示」操作。",
  opError: (code: string) => {
    if (code === "invalid-name") return "名称包含不支持的字符或为空。";
    if (code === "already-exists") return "目标位置已存在同名项目。";
    if (code === "into-self") return "不能将文件夹移动或复制到自身内部。";
    if (code === "not-found") return "文件已不存在，请刷新。";
    if (code === "outside-drive") return "仅允许操作当前已挂载的外部存储内的文件。";
    if (code === "drive-changed") return "这块盘刚才换过或拔掉了，没有动任何文件。看清现在是哪块盘再操作。";
    return `操作失败：${code}`;
  },
  freeSpace: (free: string, total: string) => `可用 ${free} / ${total}`,
  barLabel: (count: number) => `${count} 个外接盘`,
  barOne: (name: string) => name,
  promptSection: "插拔提醒",
  promptHint: "插入新的 U 盘或移动硬盘时在岛上询问是否浏览。选「否」在该盘拔出前不再打扰。",
  promptOnInsert: "插入外部存储时在岛上询问",
  snoozeLabel: "稍候提醒间隔",
  snoozeCaption: (n: number) => `${n} 分钟`,
  browseSection: "浏览与文件操作",
  showHidden: "显示隐藏文件与系统目录",
  sortLabel: "排序方式",
  sortNames: { name: "名称", mtime: "修改时间", size: "大小" } as Record<SortBy, string>,
  confirmDeleteSetting: "删除前先二次确认",
  barSection: "收起条",
  showOnBar: "有外部存储连接时在收起条显示",
};

const en: typeof zhCN = {
  isZh: false,
  title: "External storage",
  promptTitle: (name: string) => `External drive · ${name}`,
  promptBody: "Browse files on this drive?",
  promptBanner: (name: string) => `"${name}" connected. Browse its files?`,
  promptYes: "Yes",
  promptNo: "No",
  promptSnooze: "Remind later",
  emptyTitle: "No external drives",
  emptyBody: "Plug in a USB flash drive or external disk and it will appear here.",
  emptyFolder: "This folder is empty.",
  cannotRead: (name: string) => `Couldn't open "${name}": it may be gone, off limits or unreadable.`,
  refresh: "Refresh",
  settingsTip: "External storage settings",
  eject: "Safe eject",
  ejecting: "Ejecting…",
  ejected: (name: string) => `"${name}" safely ejected`,
  ejectBusy: (name: string) => `Couldn't eject "${name}": files are still in use`,
  ejectFailed: (name: string) => `Couldn't eject "${name}"`,
  goUp: "Up",
  open: "Open",
  reveal: "Show in folder",
  rename: "Rename",
  copy: "Copy",
  cut: "Cut",
  paste: "Paste here",
  cancelClipboard: "Clear",
  delete: "Delete",
  confirmDelete: "Confirm",
  cancel: "Cancel",
  save: "Save",
  dragTip: "Drag out to Explorer, Finder or WeChat",
  sendToShelf: "Send to File shelf",
  sentToShelf: (name: string) => `Added "${name}" to File shelf`,
  copiedTip: (name: string) => `Copied "${name}"`,
  cutTip: (name: string) => `Cut "${name}"`,
  pastedTip: (name: string) => `Pasted "${name}"`,
  pastedPartly: (name: string, left: number) =>
    `Pasted "${name}". ${left === 1 ? "1 item is" : `${left} items are`} still in the old place: changed during the copy, or couldn't be checked. Look before deleting.`,
  renamedTip: (name: string) => `Renamed to "${name}"`,
  deletedTip: (name: string) => `Deleted "${name}"`,
  dragUnavailable: "File shelf service is off, so direct drag-out is unavailable. Use Show in folder instead.",
  opError: (code: string) => {
    if (code === "invalid-name") return "Name is empty or contains unsupported characters.";
    if (code === "already-exists") return "An item with that name already exists.";
    if (code === "into-self") return "Cannot copy or move a folder into itself.";
    if (code === "not-found") return "That item no longer exists. Try refreshing.";
    if (code === "outside-drive") return "Operations are restricted to mounted external drives.";
    if (code === "drive-changed") return "This drive was just swapped or unplugged, so nothing was touched. Check which drive is in before trying again.";
    return `Action failed: ${code}`;
  },
  freeSpace: (free: string, total: string) => `${free} free / ${total}`,
  barLabel: (count: number) => `${count} drives`,
  barOne: (name: string) => name,
  promptSection: "Insert prompt",
  promptHint: "Ask on the island when a USB drive or external disk is plugged in. Choosing No stays quiet until unplugged.",
  promptOnInsert: "Prompt on the island when a drive is inserted",
  snoozeLabel: "Remind later delay",
  snoozeCaption: (n: number) => `${n} min`,
  browseSection: "Browsing & file actions",
  showHidden: "Show hidden files and system folders",
  sortLabel: "Sort by",
  sortNames: { name: "Name", mtime: "Modified", size: "Size" } as Record<SortBy, string>,
  confirmDeleteSetting: "Ask for confirmation before deleting",
  barSection: "Collapsed bar",
  showOnBar: "Show on the collapsed bar when drives are connected",
};

export const TEXT: Record<Locale, typeof zhCN> = { "zh-CN": zhCN, en };

export function textFor(locale: Locale = currentLocale()): typeof zhCN {
  return TEXT[locale];
}

export function promptAnswer(action: string): PromptAnswer | null {
  const labels = Object.values(TEXT);
  if (labels.some((copy) => copy.promptYes === action)) return "yes";
  if (labels.some((copy) => copy.promptNo === action)) return "no";
  return labels.some((copy) => copy.promptSnooze === action) ? "snooze" : null;
}

export const PAGE_TITLE = { "zh-CN": zhCN.title, en: en.title };
