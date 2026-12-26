import { currentLocale, onLocaleChange } from "./locale.ts";

const en = {
  title: "Session history",
  searchPlaceholder: "Search title, folder or host",
  allAgents: "All agents",
  empty: "No sessions recorded yet. Sessions the island sees from now on will show up here.",
  off: "Recording is off. Turn it on in the plugin settings.",
  settingsLost: "The history settings can't be read, so nothing is recorded or cleaned up for now. Choose how long to keep history again in the plugin settings.",
  noMatch: "Nothing matches",
  settingsTip: "Settings",
  today: "Today",
  yesterday: "Yesterday",
  remote: "Remote",
  untitled: "Untitled session",
  focusMiss: "That session is no longer open.",
  focusFail: "Couldn't jump to the session.",
  loadFail: "Couldn't load the history.",
  retry: "Try again",
  count: (n: number) => (n === 1 ? "1 session" : `${n} sessions`),
  setTitle: "Recording",
  retention: "Keep history for",
  retentionOff: "Off",
  retentionDays: (n: number) => `${n} days`,
  retentionHint: "Older records are deleted automatically. Off stops recording and clears what was recorded.",
  scopeTitle: "What to record",
  agentsLabel: "Agents",
  agentsHint: "Untick an agent to stop recording its sessions.",
  includeRemote: "Record remote (SSH) sessions",
  recordTitle: "Record session titles",
  recordTitleHint: "Titles can contain sensitive text. Turning this off also removes titles already recorded.",
  followHidden: "Follow the agents hidden on the island",
  followHiddenHint: "On by default: agents you hide in the island's agent settings are not recorded or shown here (records already saved are kept and show again once the agent is unhidden). Turn it off to record every agent.",
  note: "Only sessions the island saw while Fuyu was running are recorded, and nothing extra is scanned.",
};

const zhCN: typeof en = {
  title: "会话历史",
  searchPlaceholder: "搜索标题、目录或主机",
  allAgents: "全部代理",
  empty: "还没有记录。从现在起岛上看到的会话会出现在这里。",
  off: "记录已关闭，在插件设置里打开。",
  settingsLost: "会话历史的设置读不出来，先暂停记录，也不清理。请到插件设置里重新选一次保留多久。",
  noMatch: "没有匹配的会话",
  loadFail: "读不到会话历史。",
  retry: "重试",
  settingsTip: "设置",
  today: "今天",
  yesterday: "昨天",
  remote: "远程",
  untitled: "未命名会话",
  focusMiss: "这个会话已经不在打开状态。",
  focusFail: "没能跳到这个会话。",
  count: (n: number) => `${n} 个会话`,
  setTitle: "记录",
  retention: "历史保留",
  retentionOff: "关",
  retentionDays: (n: number) => `${n} 天`,
  retentionHint: "到期的记录会自动删除。选「关」会停止记录并清掉已有记录。",
  scopeTitle: "记录范围",
  agentsLabel: "代理",
  agentsHint: "取消勾选的代理，它的会话不再记录。",
  includeRemote: "记录远程（SSH）会话",
  recordTitle: "记录会话标题",
  recordTitleHint: "标题可能含敏感内容。关掉后，已记录的标题也会一并清除。",
  followHidden: "跟随岛上隐藏的代理",
  followHiddenHint: "默认开启：在岛的代理设置里隐藏的代理，这里不记录也不显示（已记下的记录保留，取消隐藏后会重新出现）。关掉则记录全部代理。",
  note: "只记录浮屿运行期间岛上看到的会话，不会额外扫描。",
};

const pick = () => (currentLocale() === "zh-CN" ? zhCN : en);

export let text = pick();

onLocaleChange(() => {
  text = pick();
});

export const PAGE_TITLE = { "zh-CN": zhCN.title, en: en.title };
