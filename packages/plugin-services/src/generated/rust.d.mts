export type AgentFocus = { found: boolean, };

export type AgentKeepAwakeScope = "mobileConnected" | "always";

export type AgentRemoteHosts = { hosts: Array<RemoteHostStatus>, };

export type AgentReportEntry = { id: string, name: string, phase: string, updatedAt: number, };

export type AgentSessionEntry = { key: string, provider: string, sessionId: string, title: string | null, cwd: string | null, phase: string, light: string, updatedAt: number, remoteHost: string | null, listed: boolean, unseen: boolean, compacting?: boolean, lastReply?: string, turnStartedAt?: number, failureReason?: SessionFailureReason, model?: string, activityKind?: string, };

export type AgentSessions = { sessions: Array<AgentSessionEntry>, others: Array<AgentReportEntry>, hiddenProviders?: Array<string>, };

export type AgentStartedAlert = "everyTurn" | "newSession" | "off" | "hidden";

export type AgentUsageBalance = { available?: boolean, wallets?: Array<AgentUsageWallet>, credits?: AgentUsageCredits, creditsLeft?: AgentUsageCreditsLeft, };

export type AgentUsageCredits = { today: number, sevenDay: number, total: number, totalTokens: number, sessions: number, };

export type AgentUsageCreditsLeft = { remaining?: number, unlimited: boolean, updatedAt: number, };

export type AgentUsagePrefs = { warnPercent: number, show: string, hidden?: Array<string>, codexOfficialUsage?: boolean, };

export type AgentUsageReport = { updatedAt: number | null, fiveHour: AgentUsageWindow | null, sevenDay: AgentUsageWindow | null, models: Array<AgentUsageWindow>, plan: string | null, source: string, error: string | null, balance?: AgentUsageBalance, };

export type AgentUsageWallet = { currency: string, total: string, toppedUp?: string, granted?: string, };

export type AgentUsageWindow = { name: string, used: number, resetsAt: number | null, };

export type AgentUsages = { claude: AgentUsageReport | null, codex: AgentUsageReport | null, extra?: { [key in string]: AgentUsageReport }, prefs?: AgentUsagePrefs, };

export type AgentWatch = { watching: boolean, };

export type Answer = { text: string, engine: string, local: boolean, };

export type AppEcho = { echo: JsonValue, };

export type AppVersion = { version: string, platform: string, };

export type AskMessage = { role: string, text: string, images: Array<string>, };

export type AudioOutputDevice = { id: string, name: string, kind: AudioOutputKind, isDefault: boolean, };

export type AudioOutputKind = "bluetooth" | "headphones" | "headset" | "speaker" | "monitor" | "usb" | "other";

export type BackgroundSettings = { agentAlertCompleted: boolean, agentAlertFailed: boolean, agentAlertApproval: boolean, agentAlertQuestion: boolean, agentAlertStarted: AgentStartedAlert, agentAlertSeconds: number, agentRemindSeconds: number, agentSessionHours: number, agentQuotaAlertPercent: number, agentCostBudgetDaily: number, agentCostBudgetWeekly: number, agentHiddenProviders: Array<string>, agentOrcaSessions: boolean, agentHooksAutoInstall: boolean, agentHooksAutoUpdate: boolean, agentKeepAwake: boolean, agentKeepAwakeScope: AgentKeepAwakeScope, agentKeepAwakeOnBattery: boolean, agentKeepAwakeDisplay: boolean, calendarRemindMinutes: number, calendarShowTitle: boolean, carryOverIncompleteTodos: boolean, messageNotice: MessageNoticeStyle, gameDoNotDisturb: boolean, gameModeApps: Array<GameModeApp>, notFullscreenApps: Array<NotFullscreenApp>, peripheralLowBatteryAlert: boolean, peripheralLowBatteryThreshold: number, musicEnabled: boolean, lyricsTaskbar: boolean, islandExpandShortcut: string, islandLayerShortcut: string, islandLayerShortcutChosen: boolean, };

export type Battery = { level: number | null, pluggedIn: boolean, charging: boolean, remainingMinutes: number | null, timeToFullMinutes: number | null, currentMwh: number | null, fullChargeMwh: number | null, designMwh: number | null, healthPercent: number | null, rateMw: number | null, };

export type Bounds = { x: number, y: number, width: number, height: number, };

export type CalendarEvent = { uid: string, title: string, startMs: number, endMs: number, allDay: boolean, location: string | null, meetingLink: string | null, calendar: string, declined: boolean, free: boolean, };

export type CalendarEvents = { events: Array<CalendarEvent>, problems: Array<CalendarProblem>, fetchedAt: number, fromMs: number, toMs: number, sourceCount: number, };

export type CalendarProblem = { sourceId: string, reason: string, message: string, };

export type CalendarSourceInfo = { id: string, kind: string, name: string, host: string, };

export type CalendarSources = { sources: Array<CalendarSourceInfo>, };

export type CaptureDisplay = { id: string, name: string | null, x: number, y: number, width: number, height: number, scaleFactor: number, primary: boolean, };

export type CaptureDisplays = { displays: Array<CaptureDisplay>, };

export type CaptureImage = { dataUrl: string, mime: "image/png" | "image/jpeg", width: number, height: number, bytes: number, };

export type CapturePermissions = { granted: boolean, osReady: boolean, };

export type CaptureRect = { x: number, y: number, width: number, height: number, };

export type CaptureTarget = { id: number, x: number, y: number, width: number, height: number, };

export type CaptureTargets = { targets: Array<CaptureTarget>, };

export type ClipboardCopiedImage = { ok: boolean, id?: string, width: number, height: number, };

export type ClipboardDone = { ok: boolean, };

export type ClipboardFavoriteResult = { ok: boolean, id: string, favorite: boolean, };

export type ClipboardImage = { id: string, size: "thumb" | "original", mime: "image/png" | "image/jpeg", width: number, height: number, bytes: number, data: string, };

export type ClipboardImageInfo = { width: number, height: number, bytes: number, };

export type ClipboardRemoved = { ok: boolean, id: string, };

export type ClipboardText = { id: string, text: string, truncated: boolean, copiedAt: number, favorite: boolean, masked: boolean, kind: "text" | "image" | "files" | "html", image?: ClipboardImageInfo, files?: Array<string>, html?: string, note?: string, sourceApp?: string, pinned?: boolean, };

export type ClipboardTexts = { items: Array<ClipboardText>, };

export type ClipboardWatchResult = { watching: boolean, };

export type ComputerErrorCode = "STALE_REF" | "SCREEN_LOCKED" | "RESTRICTED_APP" | "NO_PERMISSION" | "RATE_LIMITED" | "WINDOW_GONE" | "UNSUPPORTED" | "FAILED";

export type ContextApp = { name: string, id: string | null, };

export type ContextDisplays = { count: number, primary: ContextPrimary | null, };

export type ContextIdle = { idle: boolean, seconds: number, };

export type ContextNetwork = { online: boolean, kind: string | null, metered: boolean | null, };

export type ContextPower = { onBattery: boolean | null, percent: number | null, saver: boolean | null, };

export type ContextPrimary = { width: number, height: number, scale: number, };

export type ContextSnapshot = { app: ContextApp | null, idle: ContextIdle, locked: boolean | null, power: ContextPower, network: ContextNetwork, displays: ContextDisplays, };

export type ControlInterruptResult = { stopped: boolean, mode?: string, errorCode?: string, message?: string, };

export type ControlProbe = { provider: string, sessionId: string, controlTier: string, canReadHistory: boolean, canApprove: boolean, canSendPrompt: boolean, canSwitchEffort: boolean, effortOptions?: Array<string>, permissionModes?: Array<string>, canInterrupt: boolean, needsUnlock: boolean, channel?: string, cwd?: string, title?: string, hostApp?: string, running: boolean, desktopApp?: string, screenLocked: boolean, reasonCode?: string, };

export type ControlSendResult = { accepted: boolean, tierUsed: string | null, mode?: string, errorCode?: string, message?: string, };

export type DefaultEngine = { provider: string, model: string | null, };

export type DesktopMediaGrantInfo = { grantId: string, mode: DesktopMediaMode, label: string, count: number, paths: Array<string>, };

export type DesktopMediaMode = "file" | "folder";

export type DragPermissions = { granted: boolean, };

export type DragStartResult = { dropped: boolean, };

export type EngineSecret = { engine: string, hasSecret: boolean, };

export type FileShelfDragResult = { dropped: boolean, };

export type FileShelfEntry = { missing: boolean, unreachable: boolean, id: string, path: string, name: string, isDir: boolean, size: number, addedAt: number, pinned: boolean, };

export type FileShelfSnapshot = { items: Array<FileShelfEntry>, };

export type FoundSwitch = { enabled: boolean | null, config: { [key in string]: JsonValue } | null, };

export type GameModeAction = "tuck" | "quiet" | "both";

export type GameModeApp = { process: string, name: string, action: GameModeAction, onlyWhenFilled: boolean, };

export type HolidayMark = "off" | "work";

export type HostAppearance = { jellyfishStyle: string, themeMode: string, resolvedTheme: string, accentColor: string | null, appearanceMode: string, islandForm: string, };

export type HostApprovalAttendance = { plugins: Array<string>, };

export type HostApprovalDecideResult = { accepted: boolean, id: number, decision: string, };

export type HostApprovalGrantClear = { cleared: boolean, };

export type HostApprovalGrantStatus = { grant: string, };

export type HostApprovalItem = { id: number, kind: string, agent: string, sessionId: string, cwd: string | null, toolName: string, toolInput: unknown, receivedAt: number, remoteHost?: string, canDecide: boolean, sessionAllow?: SessionAllow, questions?: Array<HostApprovalQuestion>, };

export type HostApprovalList = { approvals: Array<HostApprovalItem>, at: number, };

export type HostApprovalQuestion = { question: string, header?: string, multiSelect: boolean, allowCustom: boolean, options: Array<HostApprovalQuestionOption>, };

export type HostApprovalQuestionOption = { label: string, description?: string, };

export type HostApprovalSubmitted = { id: number, };

export type HostApprovalWatch = { watching: boolean, };

export type HostAudioOutputs = { outputs: Array<AudioOutputDevice>, };

export type HostBuiltinSwitch = { enabled: boolean, config: { [key in string]: JsonValue }, };

export type HostBuiltinSwitches = { stale: boolean, switches: { [key in string]: HostBuiltinSwitch }, };

export type HostComputerActResult = { ok: boolean, mode?: "background", errorCode?: ComputerErrorCode, };

export type HostComputerCapture = { mime: string, width: number, height: number, base64: string, };

export type HostComputerNode = { ref: string, role: string, name: string, value?: string, bounds: Bounds, actions: Array<string>, enabled: boolean, focused: boolean, };

export type HostComputerSnapshot = { generationId: string, windowId: number, takenAt: number, elapsedMs: number, truncated: boolean, nodes: Array<HostComputerNode>, };

export type HostComputerStop = { stopped: boolean, until: number, };

export type HostComputerWindow = { windowId: number, pid: number, appName: string, bundleOrExe: string, title: string, bounds: Bounds, isFocused: boolean, isMinimized: boolean, restricted: boolean, };

export type HostComputerWindows = { windows: Array<HostComputerWindow>, };

export type HostDesktopDisplayInfo = { id: string, monitorKey: string, name: string | null, primary: boolean, bounds: HostDesktopRect, workArea: HostDesktopRect, scaleFactor: number, logicalWorkWidth: number, logicalWorkHeight: number, };

export type HostDesktopRect = { x: number, y: number, width: number, height: number, };

export type HostDesktopWidgetGrantClear = { cleared: boolean, removedWidgets: number, };

export type HostDesktopWidgetGrantStatus = { granted: boolean, status: string | null, requestId: number | null, retryAfterMs: number | null, };

export type HostDesktopWidgetsMutateResult = { conflict: boolean, current: string | null, version: number, };

export type HostDesktopWidgetsState = { raw: string | null, version: number, bootstrapping: boolean, supported: boolean, open: boolean, visible: boolean, builtinEnabled: boolean, displays: Array<HostDesktopDisplayInfo>, };

export type HostDisplay = { id: string, name: string | null, primary: boolean, bounds: HostRect, workArea: HostRect, scaleFactor: number, };

export type HostDisplays = { displays: Array<HostDisplay>, };

export type HostForgetMobileDevice = { removed: boolean, };

export type HostInputResult = { ok: boolean, errorCode?: ComputerErrorCode, };

export type HostLaunchAppResult = { launched: boolean, };

export type HostLinkApprovalClear = { cleared: boolean, };

export type HostMcpConnection = { id: string, name: string, transport: McpTransport, command: string | null, args: Array<string>, cwd: string | null, env: { [key in string]: string }, url: string | null, headers: { [key in string]: string }, path: string | null, };

export type HostMcpRecorded = { recorded: boolean, };

export type HostMcpServer = { id: string, name: string, transport: McpTransport, };

export type HostMcpServers = { servers: Array<HostMcpServer>, };

export type HostMediaPickStarted = { requestId: number, };

export type HostMobileAudit = { entries: Array<MobileSurfaceAuditEntry>, };

export type HostMobileAuthorized = { allowed: boolean, };

export type HostMobileGrants = { grants: Array<MobileSurfaceGrant>, };

export type HostNewSessionLog = { entries: Array<PhoneNewSessionLogEntry>, };

export type HostNotificationClosed = { closed: boolean, };

export type HostNotificationPermissions = { granted: boolean, osReady: boolean, };

export type HostNotificationShown = { id: string, shown: boolean, };

export type HostPointerClearResult = { cleared: boolean, };

export type HostPointerGrantStatus = { region: boolean, global: boolean, osReady: boolean, };

export type HostPointerRegionSpec = { id: string, x: number, y: number, width: number, height: number, enterDelayMs?: number | null, leaveDelayMs?: number | null, };

export type HostPointerSetRegionsResult = { count: number, };

export type HostPointerSubscribeResult = { active: boolean, throttleMs: number, };

export type HostPowerResult = { done: boolean, };

export type HostRadios = { bluetooth: boolean | null, wifi: boolean | null, };

export type HostReadiness = { engine: string, ready: boolean, local: boolean, images: boolean, };

export type HostRect = { x: number, y: number, width: number, height: number, };

export type HostReminder = { id: string, source: string, icon: string, title: string, detail: string | null, snoozable: boolean | null, };

export type HostReminderPushed = { route: ReminderRoute, shown: boolean, };

export type HostSelectionGrantClear = { cleared: boolean, };

export type HostSelectionGrantStatus = { granted: boolean, osReady: boolean, };

export type HostSelectionResult = { text: string | null, truncated: boolean, source: SelectionSource | null, app: string | null, at: number, };

export type HostSettingValue = { value: string | null, };

export type HostSoundPackSummary = { id: string, name: string, nameEn: string | null, events: Array<string>, };

export type HostSoundPlayed = { played: boolean, reason: string | null, };

export type HostSystemGrantClear = { cleared: boolean, };

export type HostSystemGrantStatus = { audio: boolean, display: boolean, power: boolean, apps: boolean, computer: boolean, radio: boolean, input: boolean, transcript: boolean, clipboardRead: boolean, };

export type HostSystemSnapshot = { levels: SystemLevels, audioOutputs: Array<AudioOutputDevice>, stats: SystemStats, keepAwake: PluginKeepAwakeSnapshot, at: number, };

export type HostSystemWatch = { watching: boolean, };

export type HostTopMemoryApps = { apps: Array<TopMemoryApp>, trimSupported: boolean, reclaimableCount: number, at: number, };

export type HostWindowsPermissions = { read: boolean, write: boolean, osReady: boolean, };

export type InteractiveRect = { x: number, y: number, width: number, height: number, };

export type JsonValue = number | string | boolean | Array<JsonValue> | { [key in string]: JsonValue } | null;

export type Lyrics = { source: string, lrc: string, translation: string | null, };

export type LyricsLookupQuery = { title: string, artist: string, album: string, durationMs: number, folder: string, online: boolean, chinese: boolean, trackId: string | null, sourceApp: string | null, };

export type ManagedDisplay = { id: string, rect: ManagedRect, workArea: ManagedRect, scale: number, primary: boolean, };

export type ManagedRect = { x: number, y: number, width: number, height: number, };

export type ManagedWindow = { id: string, title: string, app: string, pid: number, rect: ManagedRect, display: string, focused: boolean, minimized: boolean, maximized: boolean, };

export type ManagedWindowList = { windows: Array<ManagedWindow>, displays: Array<ManagedDisplay>, at: number, };

export type McpAuditOutcome = "succeeded" | "toolError" | "failed" | "denied";

export type McpTransport = "stdio" | "http";

export type MediaSessionSummary = { id: string, label: string, playing: boolean, };

export type MediaSessions = { activeSessionId: string | null, sessions: Array<MediaSessionSummary>, };

export type Memory = { used: number, total: number, };

export type MemoryTrimResult = { trimmedApps: number, trimmedProcesses: number, skippedProtected: number, freedBytes: number, beforeBytes: number, afterBytes: number, };

export type MessageNotice = { sender: string, title: string, body: string, actions: Array<string>, brief: boolean, };

export type MessageNoticeStyle = "line" | "banner" | "panel";

export type MobileSurfaceAuditEntry = { at: number, device: string, deviceId?: string, pluginId: string, level: MobileSurfaceLevel, method: string, outcome: MobileSurfaceAuditOutcome, };

export type MobileSurfaceAuditOutcome = "succeeded" | "denied" | "rateLimited" | "failed";

export type MobileSurfaceGrant = { pluginId: string, read: boolean, write: boolean, control: boolean, builtin: boolean, updatedAt: number, };

export type MobileSurfaceLevel = "read" | "write" | "control";

export type MobileSurfaceRateBucket = "continuous" | "discrete";

export type Network = { down: number, up: number, };

export type NewSessionAgentOption = { provider: string, permissionModes: Array<string>, effortOptions?: Array<string>, };

export type NewSessionDirOption = { id: string, label: string, path: string, };

export type NewSessionLimits = { minIntervalMs: number, perTenMinutes: number, perDay: number, maxRunning: number, };

export type NewSessionOptionsResult = { allowed: boolean, dirs?: Array<NewSessionDirOption>, agents?: Array<NewSessionAgentOption>, limits?: NewSessionLimits, };

export type NotFullscreenApp = { process: string, name: string, };

export type NotificationButton = { id: string, title: string, };

export type NowPlaying = { available: boolean, playing: boolean, audible: boolean, title: string | null, artist: string | null, album: string | null, sourceApp: string | null, sourceFrontmost: boolean, positionMs: number, durationMs: number, canSeek: boolean, canNext: boolean, canPrevious: boolean, updatedAt: number, coverDataUrl?: string, activeSessionId?: string, shuffleActive?: boolean, canShuffle?: boolean, repeatMode?: "off" | "one" | "all", canRepeat?: boolean, trackId?: string, sessions?: Array<MediaSessionSummary>, };

export type OcrBlock = { text: string, x: number, y: number, width: number, height: number, };

export type OcrQrCode = { text: string, x: number, y: number, width: number, height: number, };

export type OcrQrResult = { texts: Array<string>, codes: Array<OcrQrCode>, };

export type OcrRecognizeResult = { text: string, blocks: Array<OcrBlock>, };

export type PhoneNewSessionLogEntry = { at: number, dirLabel: string, dirPath: string, provider: string, permissionMode: string, accepted: boolean, pending: boolean, errorCode?: string, };

export type PlatformSupport = { os: string, unsupported: Array<string>, devBuild: boolean, storePackage: boolean, };

export type PluginBiometricsAvailability = { available: boolean, kind: string | null, label: string | null, devicePasscodeFallback: boolean, };

export type PluginBiometricsPermissions = { granted: boolean, };

export type PluginBiometricsResult = { verified: boolean, error: string | null, };

export type PluginHotkeyBindings = Array<PluginHotkeySpec>;

export type PluginHotkeySpec = { pluginId: string, command: string, shortcut: string, focusIsland?: boolean | null, captureSelection?: boolean | null, whenApps?: Array<string> | null, };

export type PluginHotkeySyncResult = { conflicts: { [key in string]: Array<string> }, };

export type PluginKeepAwakeSnapshot = { active: boolean, agentActive: boolean, manualActive: boolean, keepDisplay: boolean, manualExpiresAt: number | null, pluginHolders: number, heldByPlugin: boolean, };

export type PluginSecretNames = { names: Array<string>, };

export type PluginSecretValue = { value: string | null, };

export type PluginWindowInfo = { pluginId: string, windowId: string, label: string, kind: string, layer: string, title: string, width: number, height: number, x: number | null, y: number | null, visible: boolean, suppressed?: boolean, focused: boolean, alwaysOnTop: boolean, aboveFullscreen: boolean, nonActivating: boolean, frameless: boolean, contentProtected: boolean, opacity: number, displayId?: string | null, anchor?: string | null, interactiveRects?: Array<InteractiveRect>, resizable: boolean, clickThrough: boolean, focusable: boolean, ownerWidgetInstanceId?: string | null, };

export type PluginWindowList = { windows: Array<PluginWindowInfo>, };

export type PluginWindowOpenSpec = { pluginId: string, windowId: string, kind: string, layer?: string | null, title?: string | null, width: number, height: number, x?: number | null, y?: number | null, alwaysOnTop?: boolean | null, aboveFullscreen?: boolean | null, nonActivating?: boolean | null, frameless?: boolean | null, contentProtected?: boolean | null, opacity?: number | null, displayId?: string | null, anchor?: string | null, interactiveRects?: Array<InteractiveRect> | null, resizable?: boolean | null, visible?: boolean | null, clickThrough?: boolean | null, focusable?: boolean | null, ownerWidgetInstanceId?: string | null, revision?: string | null, };

export type ProtectionReason = "selfApp" | "system" | "fullscreen" | "foreground";

export type ReminderRoute = "island" | "system";

export type RemoteHostStatus = { host: string, fetchedAt: number | null, error: string | null, fetching: boolean, sessions: number, approvalError: string | null, };

export type RingingTimer = { id: string, durationMs: number, };

export type SelectionSource = "accessibility" | "clipboard";

export type SessionAllow = { id: string, kind: SessionAllowKind, summary: SessionAllowSummary, rule?: string, };

export type SessionAllowKind = "commandPrefix" | "commandExact" | "path" | "tool" | "acceptEdits";

export type SessionAllowSummary = { "zh-CN": string, en: string, };

export type SessionFailureReason = "quota" | "rateLimit" | "network" | "stopped" | "other";

export type ShellIntegrationStatus = { supported: boolean, active: boolean, extensions: Array<string>, };

export type SignInProvider = { authorizeUrl: string, exchangeUrl: string, clientId: string, scopes: Array<string>, extraParams: { [key in string]: string }, };

export type SignInStatus = { account: string, signedIn: boolean, expiresAt: number | null, scopes: Array<string>, };

export type SignedResponse = { status: number, contentType: string | null, body: string, };

export type StandbyOutcome = "rung" | "snoozed" | "removed";

export type StandbyRecord = { id: string, durationMs: number, dueAt: number, outcome: StandbyOutcome, };

export type StandbyTimer = { id: string, durationMs: number, dueAt: number, };

export type StartSessionResult = { accepted: boolean, provider?: string, sessionId?: string, pending?: boolean, errorCode?: string, message?: string, retryAfterMs?: number, dirLabel?: string, pairedName?: string, };

export type SystemLevels = { volume: number | null, muted: boolean, brightness: number | null, brightnessSettable: boolean, };

export type SystemStats = { cpu: number | null, memory: Memory | null, network: Network | null, battery: Battery | null, };

export type ToolEdit = { path: string, oldText?: string, newText?: string, patch?: string, };

export type ToolOutput = { provider: string, sessionId: string, callId: string, found: boolean, output: string, totalBytes: number, truncated: boolean, };

export type TopMemoryApp = { key: string, name: string, memoryBytes: number, processCount: number, protected: ProtectionReason | null, canTrim: boolean, };

export type TranscriptBlock = { "kind": "text", text: string, } | { "kind": "thinking", summary: string, } | { "kind": "toolUse", callId?: string, name: string, input?: string, edit?: ToolEdit, } | { "kind": "toolResult", callId?: string, name?: string, output: string, isError: boolean, truncated: boolean, exitCode?: number, durationMs?: number, added?: number, removed?: number, } | { "kind": "approval", text: string, } | { "kind": "error", message: string, };

export type TranscriptMessage = { id: string, seq: number, role: string, blocks: Array<TranscriptBlock>, model?: string, effort?: string, timestamp?: number, };

export type TranscriptTail = { provider: string, sessionId: string, mode: string, messages: Array<TranscriptMessage>, nextCursor: string | null, hasMore: boolean, };

export type TranscriptWatch = { watching: boolean, subscriptions: number, };

export type TranscriptWatchEntry = { provider: string, sessionId: string, cursor?: string, };

export type Translated = { text: string, engine: string, };

export type TranslatorEngines = { engines: Array<EngineSecret>, };

export type RustMethods = {
  "agents.control.forgetMobileDevice": { params: { deviceId: string }; result: HostForgetMobileDevice };
  "agents.control.interrupt": { params: { provider: string; sessionId: string }; result: ControlInterruptResult };
  "agents.control.newSessionLog": { params: { deviceId: string; limit?: number | null }; result: HostNewSessionLog };
  "agents.control.newSessionOptions": { params: { deviceId: string }; result: NewSessionOptionsResult };
  "agents.control.probe": { params: { provider: string; sessionId: string }; result: ControlProbe };
  "agents.control.sendAntigravity": { params: { provider: string; sessionId: string; text: string }; result: ControlSendResult };
  "agents.control.sendDesktop": { params: { provider: string; sessionId: string; text: string; steer?: boolean | null }; result: ControlSendResult };
  "agents.control.sendL1": { params: { provider: string; sessionId: string; text: string; effort?: string | null; model?: string | null; permissionMode?: string | null }; result: ControlSendResult };
  "agents.control.sendTerminal": { params: { provider: string; sessionId: string; text: string; steer?: boolean | null }; result: ControlSendResult };
  "agents.control.startSession": { params: { deviceId: string; pairedName: string; dirId: string; provider: string; text: string; permissionMode?: string | null; effort?: string | null; clientId: string }; result: StartSessionResult };
  "agents.focus": { params: { provider: string; sessionId?: string | null; cwd?: string | null; title?: string | null }; result: AgentFocus };
  "agents.remoteHosts": { params: Record<string, never> | null; result: AgentRemoteHosts };
  "agents.sessions": { params: Record<string, never> | null; result: AgentSessions };
  "agents.transcript.tail": { params: { provider: string; sessionId: string; limit?: number | null; cursor?: string | null; before?: string | null }; result: TranscriptTail };
  "agents.transcript.toolOutput": { params: { provider: string; sessionId: string; callId: string; maxBytes?: number | null }; result: ToolOutput };
  "agents.transcript.watch": { params: { subscriptions: Array<TranscriptWatchEntry> }; result: TranscriptWatch };
  "agents.usage": { params: { refresh?: boolean | null }; result: AgentUsages };
  "agents.watch": { params: { watching: boolean; seq?: number | null; activity?: boolean | null }; result: AgentWatch };
  "app.echo": { params: { value: JsonValue }; result: AppEcho };
  "app.platformSupport": { params: Record<string, never> | null; result: PlatformSupport };
  "app.version": { params: Record<string, never> | null; result: AppVersion };
  "appearance.current": { params: Record<string, never> | null; result: HostAppearance };
  "approvals.attend": { params: { plugins: Array<string>; seq: number }; result: HostApprovalAttendance };
  "approvals.clearGrant": { params: { pluginId: string }; result: HostApprovalGrantClear };
  "approvals.decide": { params: { pluginId: string; displayName: string; id: number; decision: string; message?: string | null; sessionAllowId?: string | null; answers?: { [key in string]: string } | null }; result: HostApprovalDecideResult };
  "approvals.grantStatus": { params: { pluginId: string }; result: HostApprovalGrantStatus };
  "approvals.list": { params: Record<string, never> | null; result: HostApprovalList };
  "approvals.submit": { params: { pluginId: string; displayName: string; agent: string; sessionId: string; cwd?: string | null; toolName: string; toolInput: JsonValue }; result: HostApprovalSubmitted };
  "approvals.watch": { params: { watching: boolean; seq?: number | null }; result: HostApprovalWatch };
  "builtins.follow": { params: { content: string; intact: boolean; certain: boolean; found: { [key in string]: FoundSwitch } }; result: HostBuiltinSwitches };
  "builtins.migrationSync": { params: Record<string, never> | null; result: boolean };
  "calendar.events": { params: { refresh?: boolean | null }; result: CalendarEvents };
  "calendar.sources": { params: Record<string, never> | null; result: CalendarSources };
  "capture.capture": { params: { pluginId: string; restricted?: boolean | null; displayId?: string | null; rect?: CaptureRect | null; maxWidth?: number | null; format?: string | null; quality?: number | null }; result: CaptureImage };
  "capture.displays": { params: { pluginId: string; restricted?: boolean | null }; result: CaptureDisplays };
  "capture.permissions": { params: { pluginId: string; restricted?: boolean | null }; result: CapturePermissions };
  "capture.targets": { params: { pluginId: string; restricted?: boolean | null }; result: CaptureTargets };
  "clipboard.copyImage": { params: { data: string; mime: string; width?: number | null; height?: number | null }; result: ClipboardCopiedImage };
  "clipboard.copyText": { params: { text: string }; result: ClipboardDone };
  "clipboard.history": { params: { limit?: number | null; images?: boolean | null; includeRich?: boolean | null }; result: ClipboardTexts };
  "clipboard.image": { params: { id: string; size?: string | null; maxBytes?: number | null }; result: ClipboardImage };
  "clipboard.pasteText": { params: { text: string; enter?: boolean | null }; result: ClipboardDone };
  "clipboard.remove": { params: { id: string }; result: ClipboardRemoved };
  "clipboard.setFavorite": { params: { id: string; favorite: boolean }; result: ClipboardFavoriteResult };
  "clipboard.watch": { params: { enabled: boolean }; result: ClipboardWatchResult };
  "computerControl.act": { params: { pluginId: string; restricted?: boolean | null; generationId: string; windowId: number; reference: string; action: string; value?: string | null }; result: HostComputerActResult };
  "computerControl.captureWindow": { params: { windowId: number; maxWidth?: number | null; quality?: number | null }; result: HostComputerCapture };
  "computerControl.listWindows": { params: Record<string, never> | null; result: HostComputerWindows };
  "computerControl.snapshot": { params: { pluginId: string; windowId: number; maxDepth?: number | null; interactiveOnly?: boolean | null }; result: HostComputerSnapshot };
  "computerControl.stop": { params: { pluginId?: string | null; global: boolean }; result: HostComputerStop };
  "desktopWidgets.clearGrant": { params: { pluginId: string }; result: HostDesktopWidgetGrantClear };
  "desktopWidgets.ensureAddGrant": { params: { pluginId: string; pluginName?: string | null; prompt?: boolean | null }; result: HostDesktopWidgetGrantStatus };
  "desktopWidgets.grantStatus": { params: { pluginId: string }; result: HostDesktopWidgetGrantStatus };
  "desktopWidgets.listMedia": { params: { grantId: string; pluginId: string; isFoundation?: boolean | null }; result: DesktopMediaGrantInfo };
  "desktopWidgets.mutate": { params: { before?: string | null; expectedVersion?: number | null; after: string; settingKey?: string | null }; result: HostDesktopWidgetsMutateResult };
  "desktopWidgets.pickMedia": { params: { pluginId: string; pluginName?: string | null; mode: DesktopMediaMode }; result: HostMediaPickStarted };
  "desktopWidgets.removeMedia": { params: { grantId: string; pluginId: string; isFoundation?: boolean | null }; result: boolean };
  "desktopWidgets.state": { params: Record<string, never> | null; result: HostDesktopWidgetsState };
  "desktopWidgets.syncOwnedWidgets": { params: { ownedWidgets: { [key in string]: Array<string> } }; result: boolean };
  "drag.permissions": { params: { pluginId: string; restricted?: boolean | null }; result: DragPermissions };
  "drag.start": { params: { pluginId: string; restricted?: boolean | null; paths: Array<string> }; result: DragStartResult };
  "fileShelf.add": { params: { paths: Array<string> }; result: FileShelfSnapshot };
  "fileShelf.drag": { params: { paths: Array<string> }; result: FileShelfDragResult };
  "fileShelf.list": { params: Record<string, never> | null; result: FileShelfSnapshot };
  "inputControl.keyTap": { params: { pluginId: string; restricted?: boolean | null; key: string; modifiers?: Array<string> | null }; result: HostInputResult };
  "inputControl.typeText": { params: { pluginId: string; restricted?: boolean | null; text: string }; result: HostInputResult };
  "island.pluginRequest": { params: { id: number; action: string; plugin: string; page?: string | null }; result: null };
  "localApi.forgetPluginTools": { params: { pluginId: string }; result: boolean };
  "lyrics.lookup": { params: { query: LyricsLookupQuery }; result: Lyrics | null };
  "mcpClient.connect": { params: { pluginId: string; restricted?: boolean | null; server: string }; result: HostMcpConnection };
  "mcpClient.record": { params: { pluginId: string; server: string; tool: string; outcome: McpAuditOutcome }; result: HostMcpRecorded };
  "mcpClient.servers": { params: { pluginId: string; restricted?: boolean | null }; result: HostMcpServers };
  "media.next": { params: { sessionId?: string | null }; result: NowPlaying };
  "media.nowPlaying": { params: { sessionId?: string | null; includeCover?: boolean | null }; result: NowPlaying };
  "media.playPause": { params: { sessionId?: string | null }; result: NowPlaying };
  "media.previous": { params: { sessionId?: string | null }; result: NowPlaying };
  "media.seek": { params: { positionMs: number; sessionId?: string | null }; result: NowPlaying };
  "media.sessions": { params: Record<string, never> | null; result: MediaSessions };
  "messages.notify": { params: { pluginId: string; pluginName?: string | null; notice: MessageNotice }; result: HostReminderPushed };
  "mobileSurface.audit": { params: Record<string, never> | null; result: HostMobileAudit };
  "mobileSurface.authorize": { params: { pluginId: string; device: string; level: MobileSurfaceLevel; method: string; bucket?: MobileSurfaceRateBucket | null; deviceId?: string | null }; result: HostMobileAuthorized };
  "mobileSurface.grants": { params: Record<string, never> | null; result: HostMobileGrants };
  "mobileSurface.record": { params: { pluginId: string; device: string; level: MobileSurfaceLevel; method: string; outcome: MobileSurfaceAuditOutcome; deviceId?: string | null }; result: HostMobileAuthorized };
  "mobileSurface.revoke": { params: { pluginId: string; level: MobileSurfaceLevel }; result: HostMobileGrants };
  "notifications.clearPlugin": { params: { pluginId: string }; result: HostNotificationClosed };
  "notifications.close": { params: { pluginId: string; id: string }; result: HostNotificationClosed };
  "notifications.permissions": { params: { pluginId: string }; result: HostNotificationPermissions };
  "notifications.show": { params: { pluginId: string; id: string; title: string; body?: string | null; actions?: Array<NotificationButton> | null; silent?: boolean | null }; result: HostNotificationShown };
  "ocr.readQr": { params: { pluginId: string; restricted?: boolean | null; imageDataUrl?: string | null; path?: string | null }; result: OcrQrResult };
  "ocr.recognize": { params: { pluginId: string; restricted?: boolean | null; imageDataUrl?: string | null; path?: string | null }; result: OcrRecognizeResult };
  "pluginKernel.accountRequest": { params: { plugin: string; account?: string | null; url: string; method?: string | null; headers?: { [key in string]: string } | null; body?: string | null }; result: SignedResponse };
  "pluginKernel.accountSignIn": { params: { plugin: string; provider: SignInProvider; account?: string | null }; result: SignInStatus };
  "pluginKernel.accountSignOut": { params: { plugin: string; account?: string | null }; result: SignInStatus };
  "pluginKernel.accountStatus": { params: { plugin: string; account?: string | null }; result: SignInStatus };
  "pluginKernel.activityClear": { params: { plugin: string }; result: JsonValue };
  "pluginKernel.activityList": { params: { plugin: string }; result: JsonValue };
  "pluginKernel.activityPut": { params: { plugin: string; id: string; activity: JsonValue }; result: JsonValue };
  "pluginKernel.activityRemove": { params: { plugin: string; id: string }; result: JsonValue };
  "pluginKernel.biometricsAuthenticate": { params: { plugin: string; reason: string; allowDevicePasscode?: boolean | null; displayName?: string | null; locale?: string | null }; result: PluginBiometricsResult };
  "pluginKernel.biometricsAvailable": { params: { plugin: string }; result: PluginBiometricsAvailability };
  "pluginKernel.biometricsPermissions": { params: { plugin: string }; result: PluginBiometricsPermissions };
  "pluginKernel.macosWidgetReconcile": { params: { installedPluginIds: Array<string>; locale: string }; result: JsonValue };
  "pluginKernel.macosWidgetRemoveView": { params: { pluginId: string; cardId?: string | null }; result: JsonValue };
  "pluginKernel.macosWidgetSetView": { params: { pluginId: string; pluginName: string; cardId: string; locale: string; variants: JsonValue }; result: JsonValue };
  "pluginKernel.secretClear": { params: { plugin: string }; result: PluginSecretNames };
  "pluginKernel.secretGet": { params: { plugin: string; name: string }; result: PluginSecretValue };
  "pluginKernel.secretList": { params: { plugin: string }; result: PluginSecretNames };
  "pluginKernel.secretRemove": { params: { plugin: string; name: string }; result: PluginSecretNames };
  "pluginKernel.secretSet": { params: { plugin: string; name: string; value: string }; result: PluginSecretNames };
  "pluginKernel.syncHotkeys": { params: { bindings: PluginHotkeyBindings }; result: PluginHotkeySyncResult };
  "pluginKernel.trayCardClear": { params: { plugin: string }; result: JsonValue };
  "pluginKernel.trayCardSet": { params: { plugin: string; name: string; card: JsonValue }; result: JsonValue };
  "pluginKernel.windowClaim": { params: { pluginId: string; revision: string }; result: PluginWindowList };
  "pluginKernel.windowControl": { params: { pluginId: string; windowId?: string | null; action: string; title?: string | null; layer?: string | null; width?: number | null; height?: number | null; x?: number | null; y?: number | null; alwaysOnTop?: boolean | null; aboveFullscreen?: boolean | null; nonActivating?: boolean | null; frameless?: boolean | null; contentProtected?: boolean | null; opacity?: number | null; displayId?: string | null; anchor?: string | null; interactiveRects?: Array<InteractiveRect> | null; resizable?: boolean | null; clickThrough?: boolean | null; focusable?: boolean | null }; result: PluginWindowInfo | null };
  "pluginKernel.windowList": { params: { pluginId?: string | null }; result: PluginWindowList };
  "pluginKernel.windowOpen": { params: { spec: PluginWindowOpenSpec }; result: PluginWindowInfo };
  "pluginLink.clearApproval": { params: { pluginId: string }; result: HostLinkApprovalClear };
  "pointerMonitor.clearGrant": { params: { pluginId: string }; result: HostPointerClearResult };
  "pointerMonitor.grantStatus": { params: { pluginId: string }; result: HostPointerGrantStatus };
  "pointerMonitor.releasePlugin": { params: { pluginId: string }; result: HostPointerClearResult };
  "pointerMonitor.setRegions": { params: { pluginId: string; regions: Array<HostPointerRegionSpec> }; result: HostPointerSetRegionsResult };
  "pointerMonitor.subscribe": { params: { pluginId: string; throttleMs?: number | null }; result: HostPointerSubscribeResult };
  "pointerMonitor.unsubscribe": { params: { pluginId: string }; result: HostPointerClearResult };
  "reminders.push": { params: { pluginId: string; reminder: HostReminder; pluginName?: string | null }; result: HostReminderPushed };
  "selection.clearGrant": { params: { pluginId: string }; result: HostSelectionGrantClear };
  "selection.get": { params: { pluginId: string; fallback?: boolean | null }; result: HostSelectionResult };
  "selection.grantStatus": { params: { pluginId: string }; result: HostSelectionGrantStatus };
  "settings.background": { params: Record<string, never> | null; result: BackgroundSettings };
  "settings.openPlugin": { params: { plugin: string }; result: null };
  "settings.readKey": { params: { key: string }; result: HostSettingValue };
  "settings.writeKey": { params: { key: string; before?: string | null; after?: string | null }; result: HostSettingValue };
  "shellIntegration.sync": { params: { extensions: Array<string> }; result: ShellIntegrationStatus };
  "sounds.packs": { params: Record<string, never> | null; result: Array<HostSoundPackSummary> };
  "sounds.play": { params: { name: string; pack?: string | null; volume?: number | null }; result: HostSoundPlayed };
  "systemContext.snapshot": { params: Record<string, never> | null; result: ContextSnapshot };
  "systemContext.watch": { params: { events: Array<string> }; result: Array<string> };
  "systemControl.audioOutputs": { params: Record<string, never> | null; result: HostAudioOutputs };
  "systemControl.clearGrant": { params: { pluginId: string }; result: HostSystemGrantClear };
  "systemControl.displays": { params: Record<string, never> | null; result: HostDisplays };
  "systemControl.grantStatus": { params: { pluginId: string }; result: HostSystemGrantStatus };
  "systemControl.keepAwakeStatus": { params: { pluginId?: string | null }; result: PluginKeepAwakeSnapshot };
  "systemControl.launchApp": { params: { pluginId: string; target?: string | null; path?: string | null }; result: HostLaunchAppResult };
  "systemControl.levels": { params: Record<string, never> | null; result: SystemLevels };
  "systemControl.power": { params: { pluginId: string; action: string }; result: HostPowerResult };
  "systemControl.radios": { params: Record<string, never> | null; result: HostRadios };
  "systemControl.releasePlugin": { params: { pluginId: string }; result: HostSystemGrantClear };
  "systemControl.setAudioOutput": { params: { pluginId: string; id: string }; result: HostAudioOutputs };
  "systemControl.setBrightness": { params: { pluginId: string; level: number }; result: SystemLevels };
  "systemControl.setKeepAwake": { params: { pluginId: string; active: boolean; keepDisplay?: boolean | null }; result: PluginKeepAwakeSnapshot };
  "systemControl.setMuted": { params: { pluginId: string; muted: boolean }; result: SystemLevels };
  "systemControl.setRadio": { params: { pluginId: string; bluetooth?: boolean | null; wifi?: boolean | null }; result: HostRadios };
  "systemControl.setVolume": { params: { pluginId: string; level: number }; result: SystemLevels };
  "systemControl.snapshot": { params: { pluginId?: string | null }; result: HostSystemSnapshot };
  "systemControl.stats": { params: Record<string, never> | null; result: SystemStats };
  "systemControl.topMemoryApps": { params: { limit?: number | null }; result: HostTopMemoryApps };
  "systemControl.trimMemoryApps": { params: { pluginId: string }; result: MemoryTrimResult };
  "systemControl.watch": { params: { watching: boolean; seq?: number | null }; result: HostSystemWatch };
  "timers.ringing": { params: { timers: Array<RingingTimer>; fresh: boolean }; result: null };
  "timers.standby": { params: { timers: Array<StandbyTimer>; merged: Array<string> }; result: Array<StandbyRecord> };
  "todos.add": { params: { title?: JsonValue | null; date?: JsonValue | null; project?: JsonValue | null; note?: JsonValue | null }; result: JsonValue };
  "todos.creditFocus": { params: { todoId: string; minutes: number; kind: string }; result: boolean };
  "todos.days": { params: { from?: JsonValue | null; to?: JsonValue | null }; result: JsonValue };
  "todos.list": { params: { date?: JsonValue | null }; result: JsonValue };
  "todos.note": { params: { date?: JsonValue | null }; result: JsonValue };
  "todos.remove": { params: { id?: JsonValue | null }; result: JsonValue };
  "todos.setHolidayMarks": { params: { marks: { [key in string]: HolidayMark } }; result: boolean };
  "todos.setNote": { params: { note?: JsonValue | null; append?: JsonValue | null }; result: JsonValue };
  "todos.update": { params: { id?: JsonValue | null; title?: JsonValue | null; completed?: JsonValue | null; addFocusMinutes?: JsonValue | null }; result: JsonValue };
  "translator.ask": { params: { messages: Array<AskMessage>; system?: string | null; provider?: string | null; model?: string | null }; result: Answer };
  "translator.askStatus": { params: { provider?: string | null; model?: string | null }; result: HostReadiness };
  "translator.defaultEngine": { params: { purpose?: string | null }; result: DefaultEngine };
  "translator.engines": { params: Record<string, never> | null; result: TranslatorEngines };
  "translator.rewrite": { params: { text: string; task: string; prompt?: string | null; provider?: string | null; model?: string | null }; result: Translated };
  "translator.translate": { params: { text: string; direction: string; provider?: string | null; model?: string | null }; result: Translated };
  "windowsManage.focus": { params: { pluginId: string; restricted?: boolean | null; id: string }; result: ManagedWindow };
  "windowsManage.list": { params: { pluginId: string; restricted?: boolean | null; includeMinimized?: boolean | null }; result: ManagedWindowList };
  "windowsManage.minimize": { params: { pluginId: string; restricted?: boolean | null; id: string }; result: ManagedWindow };
  "windowsManage.move": { params: { pluginId: string; restricted?: boolean | null; id: string; x: number; y: number }; result: ManagedWindow };
  "windowsManage.permissions": { params: { pluginId: string }; result: HostWindowsPermissions };
  "windowsManage.resize": { params: { pluginId: string; restricted?: boolean | null; id: string; width: number; height: number }; result: ManagedWindow };
  "windowsManage.snap": { params: { pluginId: string; restricted?: boolean | null; id: string; layout: string; display?: string | null }; result: ManagedWindow };
};

export declare const RUST_METHODS: readonly ["agents.control.forgetMobileDevice", "agents.control.interrupt", "agents.control.newSessionLog", "agents.control.newSessionOptions", "agents.control.probe", "agents.control.sendAntigravity", "agents.control.sendDesktop", "agents.control.sendL1", "agents.control.sendTerminal", "agents.control.startSession", "agents.focus", "agents.remoteHosts", "agents.sessions", "agents.transcript.tail", "agents.transcript.toolOutput", "agents.transcript.watch", "agents.usage", "agents.watch", "app.echo", "app.platformSupport", "app.version", "appearance.current", "approvals.attend", "approvals.clearGrant", "approvals.decide", "approvals.grantStatus", "approvals.list", "approvals.submit", "approvals.watch", "builtins.follow", "builtins.migrationSync", "calendar.events", "calendar.sources", "capture.capture", "capture.displays", "capture.permissions", "capture.targets", "clipboard.copyImage", "clipboard.copyText", "clipboard.history", "clipboard.image", "clipboard.pasteText", "clipboard.remove", "clipboard.setFavorite", "clipboard.watch", "computerControl.act", "computerControl.captureWindow", "computerControl.listWindows", "computerControl.snapshot", "computerControl.stop", "desktopWidgets.clearGrant", "desktopWidgets.ensureAddGrant", "desktopWidgets.grantStatus", "desktopWidgets.listMedia", "desktopWidgets.mutate", "desktopWidgets.pickMedia", "desktopWidgets.removeMedia", "desktopWidgets.state", "desktopWidgets.syncOwnedWidgets", "drag.permissions", "drag.start", "fileShelf.add", "fileShelf.drag", "fileShelf.list", "inputControl.keyTap", "inputControl.typeText", "island.pluginRequest", "localApi.forgetPluginTools", "lyrics.lookup", "mcpClient.connect", "mcpClient.record", "mcpClient.servers", "media.next", "media.nowPlaying", "media.playPause", "media.previous", "media.seek", "media.sessions", "messages.notify", "mobileSurface.audit", "mobileSurface.authorize", "mobileSurface.grants", "mobileSurface.record", "mobileSurface.revoke", "notifications.clearPlugin", "notifications.close", "notifications.permissions", "notifications.show", "ocr.readQr", "ocr.recognize", "pluginKernel.accountRequest", "pluginKernel.accountSignIn", "pluginKernel.accountSignOut", "pluginKernel.accountStatus", "pluginKernel.activityClear", "pluginKernel.activityList", "pluginKernel.activityPut", "pluginKernel.activityRemove", "pluginKernel.biometricsAuthenticate", "pluginKernel.biometricsAvailable", "pluginKernel.biometricsPermissions", "pluginKernel.macosWidgetReconcile", "pluginKernel.macosWidgetRemoveView", "pluginKernel.macosWidgetSetView", "pluginKernel.secretClear", "pluginKernel.secretGet", "pluginKernel.secretList", "pluginKernel.secretRemove", "pluginKernel.secretSet", "pluginKernel.syncHotkeys", "pluginKernel.trayCardClear", "pluginKernel.trayCardSet", "pluginKernel.windowClaim", "pluginKernel.windowControl", "pluginKernel.windowList", "pluginKernel.windowOpen", "pluginLink.clearApproval", "pointerMonitor.clearGrant", "pointerMonitor.grantStatus", "pointerMonitor.releasePlugin", "pointerMonitor.setRegions", "pointerMonitor.subscribe", "pointerMonitor.unsubscribe", "reminders.push", "selection.clearGrant", "selection.get", "selection.grantStatus", "settings.background", "settings.openPlugin", "settings.readKey", "settings.writeKey", "shellIntegration.sync", "sounds.packs", "sounds.play", "systemContext.snapshot", "systemContext.watch", "systemControl.audioOutputs", "systemControl.clearGrant", "systemControl.displays", "systemControl.grantStatus", "systemControl.keepAwakeStatus", "systemControl.launchApp", "systemControl.levels", "systemControl.power", "systemControl.radios", "systemControl.releasePlugin", "systemControl.setAudioOutput", "systemControl.setBrightness", "systemControl.setKeepAwake", "systemControl.setMuted", "systemControl.setRadio", "systemControl.setVolume", "systemControl.snapshot", "systemControl.stats", "systemControl.topMemoryApps", "systemControl.trimMemoryApps", "systemControl.watch", "timers.ringing", "timers.standby", "todos.add", "todos.creditFocus", "todos.days", "todos.list", "todos.note", "todos.remove", "todos.setHolidayMarks", "todos.setNote", "todos.update", "translator.ask", "translator.askStatus", "translator.defaultEngine", "translator.engines", "translator.rewrite", "translator.translate", "windowsManage.focus", "windowsManage.list", "windowsManage.minimize", "windowsManage.move", "windowsManage.permissions", "windowsManage.resize", "windowsManage.snap"];
