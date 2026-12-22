import type { NodeTriedText } from "../../features/plugin-kernel/nodeTried.ts";

export type CommonText = {
  close: string;
  cancel: string;
  confirm: string;
  retry: string;
  refresh: string;
  clear: string;
  saved: string;
  connecting: string;
  noMessages: string;
  ago: { justNow: string; minutes: (count: number) => string; hours: (count: number) => string; days: (count: number) => string; yesterday: (time: string) => string; date: (month: number, day: number) => string };
  more: string;
  moreInfo: string;
  learnMore: string;
  showLess: string;
  chooseFolder: string;
  openFolder: string;
  openFolderMac: string;
  showSecret: string;
  hideSecret: string;
  advanced: string;
  audioOutput: {
    title: string;
    buttonLabel: (name: string | null) => string;
    empty: string;
    switching: string;
    kinds: {
      bluetooth: string;
      headphones: string;
      headset: string;
      speaker: string;
      monitor: string;
      usb: string;
      other: string;
    };
  };
  quitConfirmHint: string;
  nodeTried: NodeTriedText;
  crash: { island: string; islandRetried: string; window: string; detail: string; detailRetried: string; devHint: string; reload: string; reloading: string; restart: string; restarting: string; openLog: string; copySummary: string; copied: string; reportIssue: string };
};

export const zhCN: CommonText = {
  close: "关闭",
  cancel: "取消",
  confirm: "确认",
  retry: "重试",
  refresh: "刷新",
  clear: "清空",
  saved: "已保存",
  connecting: "连接中",
  noMessages: "暂无消息",
  ago: { justNow: "刚刚", minutes: (count) => `${count} 分钟前`, hours: (count) => `${count} 小时前`, days: (count) => `${count} 天前`, yesterday: (time) => `昨天 ${time}`, date: (month, day) => `${month}月${day}日` },
  more: "更多操作",
  moreInfo: "查看说明",
  learnMore: "了解更多",
  showLess: "收起",
  chooseFolder: "选择文件夹…",
  openFolder: "打开文件夹",
  openFolderMac: "在访达中打开",
  showSecret: "显示密钥",
  hideSecret: "隐藏密钥",
  advanced: "高级",
  audioOutput: {
    title: "音频输出",
    buttonLabel: (name) => (name ? `切换音频输出（当前：${name}）` : "切换音频输出"),
    empty: "没有可用的输出设备",
    switching: "正在切换…",
    kinds: {
      bluetooth: "蓝牙",
      headphones: "耳机",
      headset: "耳麦",
      speaker: "扬声器",
      monitor: "显示器",
      usb: "USB 音频",
      other: "输出设备",
    },
  },
  quitConfirmHint: "再按一次 ⌘Q 退出浮屿",
  nodeTried: {
    shared: (path) => `没有用 ${path}：它所在的文件夹这台电脑上的其他用户也能改，里面的程序可能被换掉。`,
    relative: (path) => `没有用 ${path}：它来自 PATH 里的相对目录，位置不固定。`,
    old: (path, version, minimum) => `没有用 ${path}：版本是 ${version}，需要 ${minimum} 或更新。`,
    broken: (path, detail) => `没有用 ${path}：它没能运行（${detail}）。`,
    whatToDo: "可以联网后点「重试」，让浮屿下载自己的 Node.js；也可以把环境变量 FUYU_NODE 设成你信任的 node 程序的完整路径，再重启浮屿。",
  },
  crash: { island: "浮屿出了点问题", islandRetried: "重新加载后仍然出错", window: "这个窗口出了点问题", detail: "错误已记到数据文件夹的 frontend-errors.log。重新加载通常就能恢复。", detailRetried: "重新加载后仍然出错。可以重启浮屿；问题还在的话，把日志发给我们。", devHint: "界面出错，改好代码后自动恢复", reload: "重新加载", reloading: "正在重新加载…", restart: "重启浮屿", restarting: "正在重启…", openLog: "查看日志", copySummary: "复制诊断摘要", copied: "已复制", reportIssue: "预填 Issue" },
};

export const en: CommonText = {
  close: "Close",
  cancel: "Cancel",
  confirm: "Confirm",
  retry: "Retry",
  refresh: "Refresh",
  clear: "Clear",
  saved: "Saved",
  connecting: "Connecting",
  noMessages: "No messages",
  ago: { justNow: "just now", minutes: (count) => `${count} min ago`, hours: (count) => `${count} h ago`, days: (count) => (count === 1 ? "1 day ago" : `${count} days ago`), yesterday: (time) => `yesterday ${time}`, date: (month, day) => `${["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][month - 1]} ${day}` },
  more: "More actions",
  moreInfo: "More info",
  learnMore: "Learn more",
  showLess: "Show less",
  chooseFolder: "Choose folder…",
  openFolder: "Open folder",
  openFolderMac: "Open in Finder",
  showSecret: "Show key",
  hideSecret: "Hide key",
  advanced: "Advanced",
  audioOutput: {
    title: "Audio output",
    buttonLabel: (name) => (name ? `Switch audio output (current: ${name})` : "Switch audio output"),
    empty: "No audio output devices",
    switching: "Switching…",
    kinds: {
      bluetooth: "Bluetooth",
      headphones: "Headphones",
      headset: "Headset",
      speaker: "Speaker",
      monitor: "Display",
      usb: "USB audio",
      other: "Output",
    },
  },
  quitConfirmHint: "Press ⌘Q again to quit Fuyu",
  nodeTried: {
    shared: (path) => `Did not use ${path}: other users of this computer can change its folder, so the program could be replaced.`,
    relative: (path) => `Did not use ${path}: it comes from a relative folder on PATH, which has no fixed place.`,
    old: (path, version, minimum) => `Did not use ${path}: it is version ${version}, and ${minimum} or newer is needed.`,
    broken: (path, detail) => `Did not use ${path}: it could not run (${detail}).`,
    whatToDo: "Go online and retry so Fuyu downloads its own Node.js, or set the FUYU_NODE environment variable to the full path of a node program you trust and restart Fuyu.",
  },
  crash: { island: "Fuyu ran into a problem", islandRetried: "Still failing after a reload", window: "This window ran into a problem", detail: "The error was saved to frontend-errors.log in the data folder. Reloading usually fixes it.", detailRetried: "Still failing after a reload. Restart Fuyu; if it keeps happening, send us the log.", devHint: "Render error; recovers once the code is fixed", reload: "Reload", reloading: "Reloading…", restart: "Restart Fuyu", restarting: "Restarting…", openLog: "Show log", copySummary: "Copy summary", copied: "Copied", reportIssue: "Prefill issue" },
};
