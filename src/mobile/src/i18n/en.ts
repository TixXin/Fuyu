import type { TextKey } from "./zh.ts";

export const en: Record<TextKey, string> = {
  tabSessions: "Sessions",
  tabApprovals: "Approvals",
  tabTodos: "Todos",
  tabSettings: "Settings",
  sessionsEmpty: "No computer paired yet. Turn on Phone remote in Fuyu on your computer and scan its pairing code to see your AI sessions here.",
  approvalsEmpty: "Nothing is waiting for you.",
  todosEmpty: "Pair a computer to keep these todos in sync with the island.",
  settingsAbout: "About",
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
};
