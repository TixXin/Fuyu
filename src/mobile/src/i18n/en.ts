import { pushEn } from "./pushEn.ts";
import { approvalsEn } from "./approvalsEn.ts";
import { desktopEn } from "./desktopEn.ts";
import { filesEn } from "./filesEn.ts";
import { linkNoticeEn } from "./linkNoticeEn.ts";
import { destructiveEn } from "./destructiveEn.ts";
import { pluginCardEn } from "./pluginCardEn.ts";
import { computersEn } from "./computersEn.ts";
import { sessionEn } from "./sessionEn.ts";
import { approvalEn } from "./approvalEn.ts";
import { launchEn } from "./launchEn.ts";
import { auditFixEn } from "./auditFixEn.ts";
import { failureTextEn } from "./failureTextEn.ts";
import { sessionPolishEn } from "./sessionPolishEn.ts";
import { voiceEn } from "./voiceEn.ts";
import { demoEn } from "./demoEn.ts";
import { a11yEn } from "./a11yEn.ts";
import { updateEn } from "./updateEn.ts";
import { questionEn } from "./questionEn.ts";
import { pairingEn } from "./pairingEn.ts";
import { todosEn } from "./todosEn.ts";
import { diagnosticsModeEn } from "./diagnosticsModeEn.ts";
import { clipboardCoreEn } from "./clipboardCoreEn.ts";
import { computerCoreEn } from "./computerCoreEn.ts";
import { usageEn } from "./usageEn.ts";
import { pushCategoriesEn } from "./pushCategoriesEn.ts";
import { sessionEditsEn } from "./sessionEditsEn.ts";
import { planEn } from "./planEn.ts";
import { usageExtraEn } from "./usageExtraEn.ts";
import { keepAwakeEn } from "./keepAwakeEn.ts";
import { failureReasonEn } from "./failureReasonEn.ts";
import { newSessionEn } from "./newSessionEn.ts";
import { liveActivityEn } from "./liveActivityEn.ts";
import type { TextKey } from "./zh.ts";

export const en: Record<TextKey, string> = {
  tabSessions: "Sessions",
  tabApprovals: "Approvals",
  tabClipboard: "Clipboard",
  tabComputer: "Computer",
  tabTodos: "Todos",
  tabSettings: "Settings",
  pcSettingsSection: "Computer settings",
  pcTodosHint: "Synced with your computer's island",
  settingsSectionDevices: "Devices & connection",
  settingsSectionPersonalize: "Security & appearance",
  settingsSectionTools: "Tools",
  settingsHeroComputers: "{total} paired computers",
  settingsHeroPairNow: "Pair now",
  settingsRenameHint: "Change this phone's display name",
  settingsDemoRunning: "Demo",
  settingsDone: "Done",
  sessionsFilterAll: "All",
  sessionsFilterNeeds: "Waiting",
  sessionsFilterRunning: "Running",
  sessionsFilterEmptyTitle: "No sessions in this filter",
  sessionsFilterEmptyBody: "Switch back to All to see every session.",
  sessionsFilterReset: "Show all",
  sessionCopyMessage: "Copy message",
  sessionCopiedMessage: "Message copied",
  sessionNewMessages: "New messages",
  clipPastePhone: "Paste from phone",
  clipPhoneEmpty: "Nothing to paste from phone",
  clipSearchClear: "Clear search",
  pcPlayingNow: "Playing",
  approvalsEmpty: "Nothing is waiting for you.",
  todosEmpty: "Pair a computer to keep these todos in sync with the island.",
  settingsAbout: "About",
  settingsLanguage: "Language",
  langSystem: "System",
  langSystemHint: "Match your phone's language",
  settingsJelly: "Jellyfish look",
  jellyDesktop: "Match computer",
  jellyDesktopHint: "Same look as the island on your computer",
  jellyVector: "Smooth",
  jellyVectorHint: "The original rounded jellyfish",
  jellyFlat: "Flat",
  jellyFlatHint: "Pixels, closest to the original",
  jellySticker: "Outlined",
  jellyStickerHint: "Pixels with a dark outline",
  jellyMono: "One colour",
  jellyMonoHint: "Pixels in a single colour",
  jellyNeon: "Neon",
  jellyNeonHint: "Pixels, a glowing outline",
  jellyChunky: "Chunky",
  jellyChunkyHint: "Pixels, the biggest squares",
  jellyFine: "Fine",
  jellyFineHint: "Pixels, the smallest squares",
  settingsVersion: "Version",
  selfCheckTitle: "Encryption self check",
  selfCheckRun: "Run self check",
  selfCheckRunning: "Checking…",
  selfCheckPassed: "Passed in {ms} ms",
  selfCheckFailed: "Failed: {error}",
  featureSubtle: "WebCrypto",
  featureUrl: "URL",
  featureTextDecoder: "TextDecoder",
  featureYes: "available",
  featureNo: "missing",
  sessionsNone: "No AI sessions on the computer yet.",
  sessionsUntitled: "Untitled session",
  sessionsMore: "{count} more",
  timeJustNow: "just now",
  timeMinutes: "{n} min ago",
  timeHours: "{n} h ago",
  timeDays: "{n} d ago",
  settingsComputer: "Computer",
  settingsNotPaired: "No computer paired",
  settingsForget: "Unpair",
  settingsForgetConfirm: "To connect again you'll need a new pairing code from the computer.",
  settingsPhoneName: "Phone name",
  approvalAllow: "Allow",
  approvalDeny: "Deny",
  approvalDenyWithReason: "Deny with a note",
  approvalReasonPlaceholder: "Tell it why not, or what to do instead",
  approvalDenySend: "Deny and send",
  approvalQuestion: "A question for you",
  approvalAnswerOnComputer: "Answer questions like this on your computer.",
  approvalReadOnly: "This one can only be handled on your computer.",
  approvalFailed: "Couldn't send your decision",
  sessionBack: "Back",
  sessionEmpty: "No messages in this session yet.",
  sessionLoadEarlier: "Load earlier messages",
  sessionNoOutput: "(no output)",
  sessionReplyTo: "Reply to {agent}",
  sessionSend: "Send",
  sessionSendFailed: "Couldn't send. Try again in a moment.",
  sessionCannotReply: "This session can't take replies from the phone.",
  sessionNeedsUnlock: "Your computer is locked. Unlock it to reply.",
  sessionRunTitle: "How messages from your phone run",
  sessionRunHint: "Only affects messages you send from the phone. Your computer's defaults stay the same.",
  sessionRunEffort: "Reasoning effort",
  sessionRunModel: "Model",
  sessionRunFollow: "Same as session",
  sessionRunDone: "Done",
  sessionRunChange: "Change how messages run, now: {value}",
  effortLow: "Low",
  effortMedium: "Medium",
  effortHigh: "High",
  effortXhigh: "Extra high",
  effortMax: "Max",
  ...pairingEn,
  ...todosEn,
  ...diagnosticsModeEn,
  ...clipboardCoreEn,
  ...computerCoreEn,
  ...approvalsEn,
  ...desktopEn,
  ...filesEn,
  ...pluginCardEn,
  ...linkNoticeEn,
  ...destructiveEn,
  ...sessionEn,
  ...computersEn,
  ...approvalEn,
  ...launchEn,
  ...auditFixEn,
  ...sessionPolishEn,
  ...failureTextEn,
  ...voiceEn,
  ...pushEn,
  ...pushCategoriesEn,
  ...demoEn,
  ...a11yEn,
  ...updateEn,
  ...questionEn,
  ...usageEn,
  ...sessionEditsEn,
  ...planEn,
  ...usageExtraEn,
  ...keepAwakeEn,
  ...failureReasonEn,
  ...newSessionEn,
  ...liveActivityEn,
};
