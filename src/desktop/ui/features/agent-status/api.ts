import { invoke } from "@tauri-apps/api/core";
import { emitTo, listen } from "@tauri-apps/api/event";
import { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
import type { AgentEffortLabels } from "./effortLabels";

import type { AgentProvider, RemoteProvider, SessionProvider } from "./agents.ts";
import type { AgentCost, AgentUsage, HoverProviderId, HoverUsage, RelayProviderId } from "../../lib/agent-usage/types";
import { readTestNoticeRequest, readTestNoticeResult, type TestNoticeRequest, type TestNoticeResult } from "./testNotice.ts";
import { listenIslandEntry, openIslandEntry } from "../../lib/island-entry/api.ts";

export type { AgentProvider, RemoteProvider, SessionProvider } from "./agents.ts";
export type AgentTaskPhase = "idle" | "running" | "waiting" | "completed" | "failed" | "stale";

export type AgentTaskStatus = {
  phase: AgentTaskPhase;
  taskId?: string;
  updatedAt: number;
  title?: string;
};

export type ExternalAgentStatus = AgentTaskStatus & {
  id: string;
  name: string;
  host?: string;
  agent?: RemoteProvider;
  cwd?: string;
};

export type AgentStatusSnapshot = Record<AgentProvider, AgentTaskStatus> & {
  updatedAt: number;
  statusPath: string;
  others?: ExternalAgentStatus[];
};

export type AgentHooksInstallResult = {
  scriptsDir: string;
  statusPath: string;
  installedAt: number;
  remotes: RemoteResult[];
  dshBridge?: string | null;
};

export type RemoteResult = { host: string; error: string | null };

export type RemoteSetupResult = RemoteResult;

export interface AgentHooksUninstallResult {
  removedAt: number;
  remotes: RemoteSetupResult[];
}

export type HookInstallState = "absent" | "notInstalled" | "outdated" | "current" | "disabled";

export type AgentHookResult = { provider: string; error: string | null };

export type AgentHooksBatchResult = { results: AgentHookResult[]; dshBridge: string | null };

export type AgentHooksState = Partial<Record<SessionProvider, HookInstallState>> & {
  scriptsOutdated: boolean;
};

export type AgentSessionSummary = {
  provider: SessionProvider;
  sessionId: string;
  cwd: string | null;
  title: string | null;
  titleSource?: "rename" | "agent" | "prompt" | "folder" | "orca" | null;
  model: string | null;
  effort: string | null;
  phase: Exclude<AgentTaskPhase, "idle">;
  lastMessage: string | null;
  updatedAt: number;
  host: SessionHost | null;
  turnStartedAt: number | null;
  lastPrompt?: string | null;
  currentTool?: AgentToolCall | null;
  permissionMode?: AgentPermissionMode | null;
  subagents?: number;
  subagentList?: AgentSubagent[];
  replyMarker?: ReplyMarker | null;
  replyAsks?: boolean;
  backgroundTasks?: number;
  remoteHost?: string;
  compacting?: boolean;
  contextTokens?: number | null;
  contextPercent?: number | null;
  todos?: AgentTodoProgress | null;
  closed?: boolean;
  parentId?: string;
};

export type AgentSubagent = {
  id: string;
  description: string | null;
  agentType: string | null;
  currentTool: AgentToolCall | null;
  startedAt: number | null;
  updatedAt: number;
  background: boolean;
  depth: number;
};

export type AgentTodoProgress = { done: number; total: number; current: string | null };

export type ReplyMarker = "yourTurn" | "background" | "done";

export type ReplyMarkerFile = {
  agent: SessionProvider;
  path: string;
  target: string | null;
  installed: boolean;
  outdated: boolean;
  error: string | null;
};

export type ReplyMarkerState = {
  installed: boolean;
  outdated: boolean;
  files: ReplyMarkerFile[];
  oldRules: string[];
  content: string;
  remotes: RemoteResult[];
  dshBridge?: string | null;
};

export function getReplyMarkerState() {
  return invoke<ReplyMarkerState>("get_reply_marker_state");
}

export function setReplyMarker(enabled: boolean) {
  return invoke<ReplyMarkerState>("set_reply_marker", { enabled });
}

export type AgentPermissionMode = "default" | "auto" | "bypass" | "acceptEdits" | "plan";

export type AgentToolCall = {
  name: string;
  detail: string | null;
};

export type SessionHost = {
  name: string;
  exe: string | null;
  kind: "terminal" | "editor" | "app" | "remote";
};

export function getAgentHostIcon(path: string) {
  return invoke<string | null>("get_agent_host_icon", { path });
}

const AGENT_SESSIONS_CHANGED_EVENT = "agent-sessions-changed";

export function listenAgentSessionsChanged(onChange: () => void) {
  return listen<{ windowMs: number }>(AGENT_SESSIONS_CHANGED_EVENT, () => onChange());
}

export function listAgentSessions(windowHours?: number) {
  return invoke<AgentSessionSummary[]>("list_agent_sessions", { windowHours });
}

export type RemoteHostStatus = {
  host: string;
  fetchedAt: number | null;
  error: string | null;
  fetching: boolean;
  sessions?: number;
  approvalError?: string | null;
};

export type CustomRemoteHost = {
  name: string;
  user?: string | null;
  host: string;
  port?: number | null;
};

export function getAgentCustomHosts() {
  return invoke<CustomRemoteHost[]>("get_agent_custom_hosts");
}

export function addAgentRemoteHost(host: CustomRemoteHost) {
  return invoke<CustomRemoteHost[]>("add_agent_remote_host", { host });
}

export function removeAgentRemoteHost(name: string) {
  return invoke<CustomRemoteHost[]>("remove_agent_remote_host", { name });
}

export function refreshAgentRemoteHosts() {
  return invoke<void>("refresh_agent_remote_hosts");
}

export function listSshHosts() {
  return invoke<string[]>("list_ssh_hosts");
}

export function getAgentRemoteHosts() {
  return invoke<RemoteHostStatus[]>("get_agent_remote_hosts");
}

export function setAgentRemoteHosts(hosts: string[]) {
  return invoke<string[]>("set_agent_remote_hosts", { hosts });
}

export function focusAgentWindow(provider: SessionProvider, cwd: string | null, title: string | null, sessionId: string | null) {
  return invoke<boolean>("focus_agent_window", { provider, cwd, title, sessionId });
}

export function revealAgentSessionFolder(path: string) {
  return revealItemInDir(path);
}

export type EditorExtensionState = {
  app: string;
  name: string;
  installed: boolean;
  canInstall: boolean;
};

export function getEditorExtensionStates() {
  return invoke<EditorExtensionState[]>("get_editor_extension_states");
}

export function installEditorExtension(app: string) {
  return invoke<void>("install_editor_extension", { app });
}

const EDITOR_EXTENSION_MISSING_EVENT = "agent-editor-extension-missing";

export type EditorExtensionMissing = { app: string; name: string };

export function listenEditorExtensionMissing(onMissing: (editor: EditorExtensionMissing) => void) {
  return listen<EditorExtensionMissing>(EDITOR_EXTENSION_MISSING_EVENT, (event) => onMissing(event.payload));
}

const FOCUS_WINDOW_ONLY_EVENT = "agent-focus-window-only";

export type AgentFocusWindowOnly = {
  provider: SessionProvider;
  sessionId: string;
  app: string;
  name: string;
};

export function listenAgentFocusWindowOnly(onWindowOnly: (focused: AgentFocusWindowOnly) => void) {
  return listen<AgentFocusWindowOnly>(FOCUS_WINDOW_ONLY_EVENT, (event) => onWindowOnly(event.payload));
}

const FOCUS_NOT_FOUND_EVENT = "agent-focus-not-found";

export type AgentFocusNotFound = {
  provider: SessionProvider;
  sessionId: string;
  reason: "notRunning" | "hidden";
};

export function listenAgentFocusNotFound(onNotFound: (missing: AgentFocusNotFound) => void) {
  return listen<AgentFocusNotFound>(FOCUS_NOT_FOUND_EVENT, (event) => onNotFound(event.payload));
}

export function agentSessionsInFront(sessions: Pick<AgentSessionSummary, "provider" | "sessionId">[]) {
  return invoke<string[]>("agent_sessions_in_front", {
    sessions: sessions.map(({ provider, sessionId }) => ({ provider, sessionId })),
  });
}

export type { AgentCost, AgentUsage, AgentUsageError, AgentUsageErrorKind, CostTotals, HoverProviderId, HoverUsage, ResetCredit, UsageWindow } from "../../lib/agent-usage/types";

export function getAgentUsage() {
  return invoke<AgentUsage | null>("get_agent_usage");
}

export function getCodexUsage(options?: { askOpenai?: boolean; refresh?: boolean }) {
  const args: Record<string, boolean> = {};
  if (options?.askOpenai) args.askOpenai = true;
  if (options?.refresh) args.refresh = true;
  return Object.keys(args).length > 0 ? invoke<AgentUsage | null>("get_codex_usage", args) : invoke<AgentUsage | null>("get_codex_usage");
}

export function getAgentCost() {
  return invoke<AgentCost | null>("get_agent_cost");
}

export function getPlanUsage(provider: "glm" | "kimi") {
  return invoke<AgentUsage>("get_plan_usage", { provider, refresh: false });
}

export function getAntigravityUsage(refresh = false) {
  return invoke<AgentUsage>("get_antigravity_usage", { refresh });
}

export function getCursorUsage() {
  return invoke<AgentUsage>("get_cursor_usage", { refresh: false });
}

export function getHoverUsage(provider: HoverProviderId | RelayProviderId, refresh = false) {
  return invoke<HoverUsage>("get_hover_usage", { provider, refresh });
}

export type RelayProvider = RelayProviderId;

export type RelayKeyState = { saved: boolean; url: string | null; hasRefresh?: boolean };

export function setRelayKey(provider: RelayProvider, key: string, url: string | null, refreshToken: string | null = null) {
  return invoke<boolean>("set_relay_key", { provider, key, url, refreshToken });
}

export function getRelayKey(provider: RelayProvider) {
  return invoke<RelayKeyState>("get_relay_key", { provider });
}

export function getAgentHooksState() {
  return invoke<AgentHooksState>("get_agent_hooks_state");
}

export function getAgentStatus() {
  return invoke<AgentStatusSnapshot>("get_agent_status");
}

const AGENT_STATUS_CHANGED_EVENT = "agent-status-changed";

export function listenAgentStatusChanged(onChange: (snapshot: AgentStatusSnapshot) => void) {
  return listen<AgentStatusSnapshot>(AGENT_STATUS_CHANGED_EVENT, (event) => onChange(event.payload));
}

export function clearAgentProviderStatus(provider: string) {
  return invoke<AgentStatusSnapshot>("clear_agent_status", { provider });
}

export function installAgentStatusHooks() {
  return invoke<AgentHooksInstallResult>("install_agent_status_hooks");
}

export function uninstallAgentStatusHooks() {
  return invoke<AgentHooksUninstallResult>("uninstall_agent_status_hooks");
}

export function installAgentHooks(providers: string[], options?: { automatic?: boolean }) {
  return invoke<AgentHooksBatchResult>("install_agent_hooks", options?.automatic ? { providers, automatic: true } : { providers });
}

export function uninstallAgentHooks(provider: string) {
  return invoke<void>("uninstall_agent_hooks", { provider });
}

export function listAgentEffortLabels() {
  return invoke<AgentEffortLabels>("list_agent_effort_labels");
}

export function openAgentLink(url: string) {
  if (/^https?:\/\//i.test(url.trim())) void openUrl(url.trim()).catch((error: unknown) => console.error("Failed to open the link", error));
}

export function islandHasNotch() {
  return invoke<{ width: number; height: number } | null>("get_island_notch").then((notch) => notch !== null);
}

export const AGENT_TEST_NOTICE_EVENT = "agent-test-notice";
export const AGENT_TEST_NOTICE_RESULT_EVENT = "agent-test-notice-result";

export function requestAgentTestNotice(request: TestNoticeRequest) {
  return openIslandEntry(AGENT_TEST_NOTICE_EVENT, request);
}

export function listenAgentTestNotice(onRequest: (request: TestNoticeRequest) => void) {
  return listenIslandEntry(AGENT_TEST_NOTICE_EVENT, (payload) => {
    const request = readTestNoticeRequest(payload);
    if (request) onRequest(request);
  });
}

export function reportAgentTestNotice(result: TestNoticeResult) {
  return emitTo("settings", AGENT_TEST_NOTICE_RESULT_EVENT, result);
}

export function listenAgentTestNoticeResult(onResult: (result: TestNoticeResult) => void) {
  return listen<unknown>(AGENT_TEST_NOTICE_RESULT_EVENT, ({ payload }) => {
    const result = readTestNoticeResult(payload);
    if (result) onResult(result);
  });
}

export type ForegroundFullscreen = { active: boolean; onIslandMonitor: boolean };

export function getForegroundFullscreen() {
  return invoke<ForegroundFullscreen>("get_foreground_fullscreen");
}

export function listenForegroundFullscreen(handler: (view: ForegroundFullscreen) => void) {
  return listen<ForegroundFullscreen>("foreground-fullscreen-changed", ({ payload }) => handler(payload));
}

export function notifyAgent(tag: string, title: string, body: string) {
  return invoke<boolean>("agent_notify", { tag, title, body });
}

export function listenAgentNotificationOpened(handler: () => void) {
  return listenIslandEntry("agent-notification-opened", () => handler());
}
