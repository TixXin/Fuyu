import { pushZh } from "./pushZh.ts";
import { approvalsZh } from "./approvalsZh.ts";
import { desktopZh } from "./desktopZh.ts";
import { filesZh } from "./filesZh.ts";
import { linkNoticeZh } from "./linkNoticeZh.ts";
import { destructiveZh } from "./destructiveZh.ts";
import { pluginCardZh } from "./pluginCardZh.ts";
import { computersZh } from "./computersZh.ts";
import { sessionZh } from "./sessionZh.ts";
import { approvalZh } from "./approvalZh.ts";
import { launchZh } from "./launchZh.ts";
import { auditFixZh } from "./auditFixZh.ts";
import { failureTextZh } from "./failureTextZh.ts";
import { sessionPolishZh } from "./sessionPolishZh.ts";
import { voiceZh } from "./voiceZh.ts";
import { demoZh } from "./demoZh.ts";
import { a11yZh } from "./a11yZh.ts";
import { updateZh } from "./updateZh.ts";
import { questionZh } from "./questionZh.ts";
import { pairingZh } from "./pairingZh.ts";
import { todosZh } from "./todosZh.ts";
import { diagnosticsModeZh } from "./diagnosticsModeZh.ts";
import { clipboardCoreZh } from "./clipboardCoreZh.ts";
import { computerCoreZh } from "./computerCoreZh.ts";
import { usageZh } from "./usageZh.ts";
import { pushCategoriesZh } from "./pushCategoriesZh.ts";
import { sessionEditsZh } from "./sessionEditsZh.ts";
import { planZh } from "./planZh.ts";
import { usageExtraZh } from "./usageExtraZh.ts";
import { keepAwakeZh } from "./keepAwakeZh.ts";
import { failureReasonZh } from "./failureReasonZh.ts";
import { newSessionZh } from "./newSessionZh.ts";
import { liveActivityZh } from "./liveActivityZh.ts";

export const zh = {
  tabSessions: "会话",
  tabApprovals: "审批",
  tabClipboard: "剪贴板",
  tabComputer: "电脑",
  tabTodos: "待办",
  tabSettings: "设置",
  pcSettingsSection: "电脑设置",
  pcTodosHint: "与电脑岛上的待办实时同步",
  settingsSectionDevices: "设备与连接",
  settingsSectionPersonalize: "安全与外观",
  settingsSectionTools: "工具",
  settingsHeroComputers: "已配对 {total} 台电脑",
  settingsHeroPairNow: "去配对",
  settingsRenameHint: "修改这台手机的显示名称",
  settingsDemoRunning: "演示模式",
  settingsDone: "完成",
  sessionsFilterAll: "全部",
  sessionsFilterNeeds: "等你",
  sessionsFilterRunning: "运行中",
  sessionsFilterEmptyTitle: "这一类下没有会话",
  sessionsFilterEmptyBody: "切回「全部」即可看到所有会话。",
  sessionsFilterReset: "看全部",
  sessionCopyMessage: "复制消息",
  sessionCopiedMessage: "已复制消息",
  sessionNewMessages: "有新消息",
  clipPastePhone: "粘贴手机剪贴板",
  clipPhoneEmpty: "手机剪贴板里没有文字",
  clipSearchClear: "清空搜索",
  pcPlayingNow: "播放中",
  approvalsEmpty: "没有等你处理的审批。",
  todosEmpty: "配对电脑后，这里和岛上的待办实时同步。",
  settingsAbout: "关于",
  settingsLanguage: "语言",
  langSystem: "跟随系统",
  langSystemHint: "和手机的系统语言一致",
  settingsJelly: "水母画风",
  jellyDesktop: "跟随电脑",
  jellyDesktopHint: "和电脑上的岛一样，那边换了这里也换",
  jellyVector: "矢量",
  jellyVectorHint: "原来的圆润水母",
  jellyFlat: "扁平",
  jellyFlatHint: "像素，最接近原样",
  jellySticker: "描边",
  jellyStickerHint: "像素，带深色描边",
  jellyMono: "单色",
  jellyMonoHint: "像素，只用一个颜色",
  jellyNeon: "霓虹",
  jellyNeonHint: "像素，发光的轮廓",
  jellyChunky: "大颗粒",
  jellyChunkyHint: "像素，格子最粗",
  jellyFine: "精细",
  jellyFineHint: "像素，格子最细",
  settingsVersion: "版本",
  selfCheckTitle: "加密自检",
  selfCheckRun: "运行自检",
  selfCheckRunning: "正在自检…",
  selfCheckPassed: "通过，用时 {ms} 毫秒",
  selfCheckFailed: "失败：{error}",
  featureSubtle: "WebCrypto",
  featureUrl: "URL",
  featureTextDecoder: "TextDecoder",
  featureYes: "可用",
  featureNo: "缺失",
  sessionsNone: "电脑上还没有 AI 会话。",
  sessionsUntitled: "未命名会话",
  sessionsMore: "还有 {count} 个",
  timeJustNow: "刚刚",
  timeMinutes: "{n} 分钟前",
  timeHours: "{n} 小时前",
  timeDays: "{n} 天前",
  settingsComputer: "电脑",
  settingsNotPaired: "还没配对电脑",
  settingsForget: "取消配对",
  settingsForgetConfirm: "取消后要在电脑上重新生成配对码，再扫一次才能连。",
  settingsPhoneName: "手机名字",
  approvalAllow: "批准",
  approvalDeny: "拒绝",
  approvalDenyWithReason: "拒绝并附一句话",
  approvalReasonPlaceholder: "告诉它为什么不行，或者该怎么做",
  approvalDenySend: "拒绝并发送",
  approvalQuestion: "有问题要你回答",
  approvalAnswerOnComputer: "这类提问请在电脑上回答。",
  approvalReadOnly: "这条只能在电脑上处理。",
  approvalFailed: "没处理成功",
  sessionBack: "返回",
  sessionEmpty: "这个会话还没有消息。",
  sessionLoadEarlier: "加载更早的消息",
  sessionNoOutput: "（没有输出）",
  sessionReplyTo: "回复 {agent}",
  sessionSend: "发送",
  sessionSendFailed: "没发出去，稍后再试。",
  sessionCannotReply: "这个会话不支持从手机回复。",
  sessionNeedsUnlock: "电脑锁屏了，解锁后才能回复。",
  sessionRunTitle: "从手机发的消息怎么跑",
  sessionRunHint: "只影响从手机发出去的消息，电脑上的默认设置不变。",
  sessionRunEffort: "推理强度",
  sessionRunModel: "模型",
  sessionRunFollow: "跟随会话",
  sessionRunDone: "完成",
  sessionRunChange: "调整从手机发的消息怎么跑，现在是：{value}",
  effortLow: "低",
  effortMedium: "中",
  effortHigh: "高",
  effortXhigh: "超高",
  effortMax: "最高",
  ...pairingZh,
  ...todosZh,
  ...diagnosticsModeZh,
  ...clipboardCoreZh,
  ...computerCoreZh,
  ...approvalsZh,
  ...desktopZh,
  ...filesZh,
  ...pluginCardZh,
  ...linkNoticeZh,
  ...destructiveZh,
  ...sessionZh,
  ...computersZh,
  ...approvalZh,
  ...launchZh,
  ...auditFixZh,
  ...sessionPolishZh,
  ...failureTextZh,
  ...voiceZh,
  ...pushZh,
  ...pushCategoriesZh,
  ...demoZh,
  ...a11yZh,
  ...updateZh,
  ...questionZh,
  ...usageZh,
  ...sessionEditsZh,
  ...planZh,
  ...usageExtraZh,
  ...keepAwakeZh,
  ...failureReasonZh,
  ...newSessionZh,
  ...liveActivityZh,
};

export type TextKey = keyof typeof zh;
