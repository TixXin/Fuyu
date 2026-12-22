export type ClipboardPrivacyText = {
  forgetCleared: string;
  forgetClearedHint: string;
  secretExpiry: string;
  secretExpiryHint: string;
  secretExpiryOption: (minutes: number) => string;
  maxText: string;
  maxTextHint: string;
  maxTextOption: (kb: number) => string;
  truncated: string;
  recordRemote: string;
  recordRemoteHint: string;
  otherDevice: string;
  readAccess: string;
  readAccessState: Record<"allow" | "ask" | "deny", string>;
  openPasteboardSettings: string;
  readDenied: string;
};

const zhDuration = (minutes: number) => {
  if (minutes === 0) return "不删";
  if (minutes < 60) return `${minutes} 分钟后`;
  if (minutes < 24 * 60) return `${minutes / 60} 小时后`;
  return `${minutes / (24 * 60)} 天后`;
};

const enDuration = (minutes: number) => {
  if (minutes === 0) return "Never";
  if (minutes < 60) return `After ${minutes} min`;
  if (minutes < 24 * 60) return minutes === 60 ? "After 1 hour" : `After ${minutes / 60} hours`;
  const days = minutes / (24 * 60);
  return days === 1 ? "After 1 day" : `After ${days} days`;
};

const size = (kb: number) => (kb >= 1024 ? `${kb / 1024} MB` : `${kb} KB`);

export const zhCN: ClipboardPrivacyText = {
  forgetCleared: "剪贴板被清空时删掉刚记下的那条",
  forgetClearedHint: "密码管理器复制密码后过一会儿会清空剪贴板；刚记下 2 分钟内的那条（不含收藏）跟着从历史里删掉。",
  secretExpiry: "打码的条目自动删除",
  secretExpiryHint: "按最后一次复制的时间算；收藏的、因为图里有密钥而打码的图片不删。",
  secretExpiryOption: zhDuration,
  maxText: "单条文字大小上限",
  maxTextHint: "超过的只记前面一段并标「已截断」，贴回去的不是完整原文；格式（HTML）超过上限时不记。",
  maxTextOption: (kb) => (kb === 0 ? "不限" : size(kb)),
  truncated: "已截断",
  recordRemote: "记录其他设备复制的内容",
  recordRemoteHint: "iPhone、iPad 或另一台 Mac 经接力（通用剪贴板）传来的内容；来源显示为「其他设备」。",
  otherDevice: "其他设备",
  readAccess: "读取剪贴板（macOS 隐私设置）",
  readAccessState: {
    allow: "已允许：浮屿在后台记录复制的内容，系统不再提示。",
    ask: "macOS 可能在浮屿读剪贴板时提示你；在系统设置里把浮屿设为「允许」就不再问。",
    deny: "已拒绝：剪贴板记录已停。要恢复，在系统设置里把浮屿改为「允许」。",
  },
  openPasteboardSettings: "打开系统设置",
  readDenied: "macOS 拒绝了浮屿读取剪贴板，记录已停",
};

export const en: ClipboardPrivacyText = {
  forgetCleared: "Forget the last entry when the clipboard is cleared",
  forgetClearedHint: "Password managers clear the clipboard a while after copying a password; the entry recorded in the last 2 minutes (unless starred) is removed from history too.",
  secretExpiry: "Delete masked entries",
  secretExpiryHint: "Counted from the last copy; starred entries and images masked for a key in the picture are kept.",
  secretExpiryOption: enDuration,
  maxText: "Size limit per text entry",
  maxTextHint: "Longer text keeps only its beginning and is marked “Truncated”, so pasting it back is not the full original; formatting (HTML) over the limit is dropped.",
  maxTextOption: (kb) => (kb === 0 ? "No limit" : size(kb)),
  truncated: "Truncated",
  recordRemote: "Record content copied on other devices",
  recordRemoteHint: "Content from an iPhone, iPad or another Mac via Handoff (Universal Clipboard); its source shows as “Other device”.",
  otherDevice: "Other device",
  readAccess: "Clipboard reading (macOS privacy)",
  readAccessState: {
    allow: "Allowed: Fuyu records what you copy in the background without prompts.",
    ask: "macOS may ask you when Fuyu reads the clipboard; set Fuyu to Allow in System Settings to stop the prompts.",
    deny: "Denied: clipboard history has stopped. To resume, set Fuyu to Allow in System Settings.",
  },
  openPasteboardSettings: "Open System Settings",
  readDenied: "macOS denied Fuyu clipboard access, so recording has stopped",
};
