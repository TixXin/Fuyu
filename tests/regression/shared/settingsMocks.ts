import { emit } from "@tauri-apps/api/event";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import catalog from "../../../src/desktop/ui/features/builtins.json";
import { IM_SOURCE_IDS, type ImSourceId } from "../../../src/desktop/ui/features/messages/im-sources/imSourcesState";
import type { MailSnapshot } from "../../../src/desktop/ui/features/messages/mail/api";
import { BUILTIN_PLUGINS_CHANGED, type BuiltinPlugin } from "../../../src/desktop/ui/features/plugin-kernel/api";
import { DEMO_CURRENT_VERSION } from "./updateDemo";
import { claudeUsageMock, claudeUsageState, workbuddyState } from "./claudeUsageMock";
import { agentConfigDirsMock } from "./agentConfigDirsMock";
import { githubMirrorsMock } from "./githubMirrorsMock";
import { mobileNewSessionMock } from "./mobileNewSessionMock";
import { systemPermissionsMock } from "./systemPermissionsMock";
import { updateRuntimeMock } from "./updateRuntimeMock";

let builtins: BuiltinPlugin[] | null = null;
const INSTALLED_MOCK_IM_SOURCES = new Set<ImSourceId>(["telegram", "feishu"]);

export function mockBuiltinPlugins(): BuiltinPlugin[] {
  if (!builtins) {
    const stored = JSON.parse(globalThis.localStorage?.getItem("fuyu-settings") ?? "{}") as Record<string, unknown>;
    const voice = JSON.parse(globalThis.localStorage?.getItem("fuyu-voice-input") ?? "{}") as Record<string, unknown>;
    const allOn = new URLSearchParams(globalThis.location?.search ?? "").get("state") === "on";
    builtins = catalog.plugins.map(({ id, kind }) => ({
      id,
      kind: kind === "essential" ? "essential" : "builtin",
      enabled: id === "screenshot" ? stored.screenshotEnabled === true : id === "voice-input" ? voice.enabled === true : true,
      background: [],
      config: id === "messages"
        ? {
            qq: true,
            wechat: true,
            mail: stored.mailEnabled !== false,
            ...(allOn ? Object.fromEntries(IM_SOURCE_IDS.map((source) => [source, true])) : {}),
          }
        : {},
    }));
  }
  return builtins.map((plugin) => ({ ...plugin, config: { ...plugin.config } }));
}

const demoUpdate = Boolean((globalThis as { fuyuDemoUpdate?: boolean }).fuyuDemoUpdate);
let revision = 0;
export const commands: string[] = [];
export const revokedPermissions: string[] = [];
export const marketInstalls: Record<string, unknown>[] = [];
export const keybindingCalls: Record<string, unknown>[] = [];
export const mailCalls: { command: string; args: Record<string, unknown> }[] = [];
export const translateCalls: Record<string, unknown>[] = [];
export const listProviderModelsCalls: Record<string, unknown>[] = [];
const savedTranslationSecrets = new Set<string>(["deepseek"]);
export const settingsLayoutCalls: { layout: string; animate: boolean; defaultSize?: { width: number; height: number } }[] = [];
let mockPluginHostSafeMode: { mode: "manual" | "auto"; reason: string | null } | null = null;
export function setMockPluginHostSafeMode(next: { mode: "manual" | "auto"; reason: string | null } | null) {
  mockPluginHostSafeMode = next;
}
const mailbox = (email: string, extra: Partial<MailSnapshot> = {}): MailSnapshot => ({
  revision: ++revision, email, configured: true, enabled: true, syncing: false, status: "connected",
  unreadCount: 2, items: [], lastSyncedAt: 0, error: null, ...extra,
});
let mailboxes: MailSnapshot[] = [mailbox("demo@qq.com"), mailbox("louis@163.com", { status: "authRequired", enabled: false, unreadCount: null })];
let replyMarkerOn = false;
export const REPLY_MARKER = {
  path: "C:\\Users\\demo\\.claude\\CLAUDE.md",
  target: "D:\\dotfiles\\AGENTS.md",
  dangling: "C:\\Users\\demo\\.gemini\\GEMINI.md is a link to E:\\gone\\GEMINI.md, which does not exist",
  content: "<!-- fuyu: reply marker v5 -->\n## Reply status marker",
};
const replyMarker = () => ({
  installed: replyMarkerOn,
  outdated: false,
  files: [
    { agent: "claudeCode", path: REPLY_MARKER.path, target: REPLY_MARKER.target, installed: replyMarkerOn, outdated: false, error: null },
    { agent: "codex", path: "C:\\Users\\demo\\.codex\\AGENTS.md", target: REPLY_MARKER.target, installed: replyMarkerOn, outdated: false, error: null },
    { agent: "antigravity", path: "C:\\Users\\demo\\.gemini\\GEMINI.md", target: null, installed: false, outdated: false, error: REPLY_MARKER.dangling },
  ],
  oldRules: [],
  content: REPLY_MARKER.content,
  remotes: [],
});
export const replyMarkerCalls: boolean[] = [];
export const desktopMonitors = { value: [{ key: "0,0:1920x1080", name: "DISPLAY1", width: 1920, height: 1080, scaleFactor: 1.5, isPrimary: true, workWidth: 1280, workHeight: 688 },
  { key: "1920,0:2560x1440", name: "DISPLAY2", width: 2560, height: 1440, scaleFactor: 1.25, isPrimary: false, workWidth: 2048, workHeight: 1112 }] };
export const desktopWidgetsCalls: { enabled: boolean; monitorKey: string | null }[] = [];
export const openedUrls: string[] = [], themeMarket: { offline: boolean; savedAt: number | null } = { offline: false, savedAt: null }, islandDock: { edge: string | null; taskbar: boolean; docked: string[] } = { edge: null, taskbar: false, docked: [] };
export const islandNotch: { value: { width: number; height: number } | null } = { value: new URLSearchParams(location.search).has("notch") ? { width: 200, height: 32 } : null };
export const islandTopInset: { value: boolean } = { value: new URLSearchParams(location.search).get("state") === "on" || new URLSearchParams(location.search).has("topBar") };
mockIPC((command, payload) => {
  commands.push(command);
  const args = (payload ?? {}) as Record<string, unknown>;
  if (command === "revoke_plugin_sensitive_permission") revokedPermissions.push(String(args.permission));
  if (command === "install_market_plugin") marketInstalls.push(args);
  if (command === "plugin:opener|open_url") openedUrls.push(String(args.url));
  if (command === "set_plugin_keybinding") {
    keybindingCalls.push(args);
    command = "list_plugins";
  }
  switch (command) {
    case "get_system_low_power_mode": return false;
    case "take_pending_plugin_packages": return [];
    case "set_power_runtime_state": case "set_desktop_widget_rects": case "set_desktop_widgets_interactive": case "open_desktop_widget_island_page": return null;
    case "get_desktop_widgets_status": return { supported: true, open: false, visible: false, suspended: false, monitorKey: null, platform: "windows" };
    case "list_desktop_widget_monitors": return desktopMonitors.value;
    case "set_desktop_widgets_enabled": {
      const monitorKey = typeof args.monitorKey === "string" ? args.monitorKey : null;
      desktopWidgetsCalls.push({ enabled: Boolean(args.enabled), monitorKey });
      return { supported: true, open: Boolean(args.enabled), visible: Boolean(args.enabled), suspended: false, monitorKey: monitorKey ?? "0,0:1920x1080", platform: "windows" };
    }
    case "get_builtin_plugins": return mockBuiltinPlugins();
    case "get_app_notices_state": return {
      status: "listening",
      error: null,
      apps: [
        { id: "com.squirrel.Teams.Teams", name: "Microsoft Teams", coveredBy: null },
        { id: "com.squirrel.Feishu.Feishu", name: "飞书", coveredBy: "feishu" },
      ],
    };
    case "set_builtin_plugin_enabled": {
      const list = mockBuiltinPlugins();
      builtins = list.map((plugin) => (plugin.id === String(args.id) ? { ...plugin, enabled: Boolean(args.enabled) } : plugin));
      void emit(BUILTIN_PLUGINS_CHANGED, mockBuiltinPlugins());
      return mockBuiltinPlugins();
    }
    case "set_builtin_plugin_config": {
      const list = mockBuiltinPlugins();
      builtins = list.map((plugin) => (
        plugin.id === String(args.id)
          ? { ...plugin, config: { ...plugin.config, [String(args.key)]: args.value } }
          : plugin
      ));
      void emit(BUILTIN_PLUGINS_CHANGED, mockBuiltinPlugins());
      return mockBuiltinPlugins();
    }
    case "get_reply_marker_state": return replyMarker();
    case "set_hide_native_osd": return null;
    case "get_island_notch": return islandNotch.value; case "get_island_top_inset": return islandTopInset.value; case "set_island_edge": islandDock.docked.push(String(args.edge)); return null;
    case "get_island_edge": return islandDock.edge; case "get_island_taskbar": return { docked: islandDock.taskbar, placed: islandDock.taskbar, light: false }; case "get_taskbar_layout": return islandDock.taskbar ? [{ edge: "bottom" }] : [];
    case "get_island_expand_shortcut_problem": return null;
    case "get_editor_extension_states":
      return [
        { app: "code", name: "VS Code", installed: true, canInstall: true },
        { app: "cursor", name: "Cursor", installed: false, canInstall: true },
      ];
    case "install_editor_extension": return null;
    case "screenshot_shortcut_status": return [{ action: "translate", problem: "taken" }];
    case "set_reply_marker": replyMarkerCalls.push(replyMarkerOn = Boolean(args.enabled)); return replyMarker();
    case "get_launch_at_startup": return false;
    case "get_local_api_info": return { running: true, url: "http://127.0.0.1:39271/v1", configPath: "C:\\Users\\demo\\.fuyu\\local-api.json" };
    case "reset_local_api_token": return { running: true, url: "http://127.0.0.1:39271/v1", configPath: "C:\\Users\\demo\\.fuyu\\local-api.json", outdatedCopy: "C:\\Users\\demo\\AppData\\Roaming\\com.tixxin.fuyu\\local-api.json" };
    case "copy_local_api_token": return null;
    case "get_mcp_setup": return mcpSetup(null);
    case "get_mcp_servers": return [];
    case "get_mcp_audit": return [];
    case "get_local_api_plugin_tools":
      return { tools: [{ key: "@fuyu/weather/forecast", name: "fuyu_weather__forecast", plugin: "@fuyu/weather", pluginName: "天气", tool: "forecast", title: { "zh-CN": "天气预报", en: "Forecast" }, description: "Weather for a city.", readOnly: true, official: true, enabled: true }, { key: "@ann/tools/run", name: "ann_tools__run", plugin: "@ann/tools", pluginName: "小工具", tool: "run", title: { "zh-CN": "跑一下", en: "Run" }, description: "Runs it.", readOnly: false, official: false, enabled: false }] };
    case "install_mcp_client": return mcpSetup(String(args.client));
    case "get_data_home": return { home: "C:\\Users\\demo\\.fuyu", defaultHome: "C:\\Users\\demo\\.fuyu", source: "default" };
    case "collect_diagnostic_summary": return { markdown: "`FuyuDiag v0.3.16-beta.10 windows-x86_64 gpu=auto safe=0`\n\n## Environment\n- App: Fuyu v0.3.16-beta.10", fingerprint: "FuyuDiag v0.3.16-beta.10 windows-x86_64 gpu=auto safe=0", latestCrashAtMs: null, latestLogFile: null, logFiles: [] };
    case "get_webview_gpu_state": return { supported: true, configuredMode: "auto", activeMode: "auto", autoEnabled: false, autoReason: null, restartRequired: false, gpuUnstable: false };
    case "set_webview_gpu_mode": {
      const mode = args.mode === "warp" ? "warp" : "auto";
      return { supported: true, configuredMode: mode, activeMode: "auto", autoEnabled: false, autoReason: null, restartRequired: mode !== "auto", gpuUnstable: false };
    }
    case "clear_webview_gpu_cache_and_restart":
    case "restart_island":
      return null;
    case "set_settings_window_layout":
      settingsLayoutCalls.push({
        layout: String(args.layout ?? ""),
        animate: Boolean(args.animate),
        ...(args.defaultSize && typeof args.defaultSize === "object"
          ? { defaultSize: args.defaultSize as { width: number; height: number } }
          : {}),
      });
      return null;
    case "get_plugin_host_connection":
      return { enabled: false, port: null, token: null, safeMode: mockPluginHostSafeMode };
    case "get_sync_status":
    case "set_sync_config":
      return { phase: "off", folder: null, deviceId: "demo-device-id", lastSyncAt: null, lastError: null, confirm: null, categories: ["todos", "snippets", "links", "settings", "presets"].map((category) => ({ category, state: "waiting", message: null, lastSyncAt: null })), optionalGroups: [], devices: [], skippedFiles: [] };
    case "sync_now":
    case "confirm_sync_deletions":
      return null;
    case "update_backup_list": return {
      backups: [{ id: "pre-update-0.3.9-20261115-100000", fromVersion: "0.3.9", toVersion: "0.4.0", createdAt: Date.UTC(2026, 10, 15, 2), size: 245760, files: 12, skipped: [] }],
      brokenFiles: [],
      pendingRestore: null,
    };
    case "set_launch_at_startup": return null;
    case "get_default_todo_save_directory": return "";
    case "get_clipboard_history":
    case "set_clipboard_history_settings":
      return { settings: { enabled: true, captureImages: true, maxItems: 100, shortcut: "Ctrl+Shift+V", shortcutEnabled: true, openIn: "window", popupPosition: "cursor", autoPaste: true, terminalImagePath: true, retentionDays: 0, skipSensitive: true, winV: false, secrets: "mask", excludedApps: [], captureFiles: true, captureHtml: true, ocr: true, ...(args.settings as object | undefined) }, items: [] };
    case "get_agent_status": return { codex: { phase: "idle", updatedAt: 0 }, claudeCode: { phase: "idle", updatedAt: 0 }, updatedAt: 0, statusPath: "C:\\Users\\demo\\AppData\\Roaming\\com.tixxin.fuyu\\agent-status.json" };
    case "get_qq_mail_state": return mailboxes;
    case "refresh_qq_mail": {
      mailCalls.push({ command, args });
      const email = String(args.email).trim().toLowerCase();
      return mailboxes.find((box) => box.email === email) ?? mailbox(email);
    }
    case "connect_qq_mail":
    case "disconnect_qq_mail":
    case "set_qq_mail_enabled": {
      mailCalls.push({ command, args });
      const email = String(args.email).trim().toLowerCase();
      const next = command === "disconnect_qq_mail"
        ? mailbox(email, { configured: false, enabled: false, status: "disconnected", unreadCount: null })
        : mailbox(email, { enabled: args.enabled !== false, status: args.enabled === false ? "paused" : "connected" });
      mailboxes = [...mailboxes.filter((box) => box.email !== email), ...(next.configured ? [next] : [])];
      return next;
    }
    case "get_qq_notification_state": return { revision: ++revision, enabled: true, status: "listening", items: [], error: null };
    case "get_im_sources_state": {
      const msgConfig = mockBuiltinPlugins().find((plugin) => plugin.id === "messages")?.config ?? {};
      const target = typeof args.source === "string" ? (args.source as ImSourceId) : null;
      const ids = target ? [target] : IM_SOURCE_IDS;
      return ids.map((source) => {
        const enabled = msgConfig[source] === true;
        return {
          source,
          revision: ++revision,
          enabled,
          installed: INSTALLED_MOCK_IM_SOURCES.has(source),
          status: enabled ? "listening" : "disabled",
          items: [],
          error: null,
        };
      });
    }
    case "set_im_source_auto_clear":
    case "retry_im_source": {
      const source = String(args.source) as ImSourceId;
      const msgConfig = mockBuiltinPlugins().find((plugin) => plugin.id === "messages")?.config ?? {};
      const enabled = msgConfig[source] === true;
      return {
        source,
        revision: ++revision,
        enabled,
        installed: INSTALLED_MOCK_IM_SOURCES.has(source),
        status: enabled ? "listening" : "disabled",
        items: [],
        error: null,
      };
    }
    case "request_im_notification_access": return "allowed";
    case "open_im_notification_settings": return null;
    case "set_wechat_expose_ui": case "set_wechat_hide_taskbar_button": case "set_wechat_watch_filter": return { revision: ++revision, enabled: true, status: "listening", pending: false, lastAttentionAt: null, error: null };
    case "has_translation_secret": return savedTranslationSecrets.has(String(args.provider ?? "deepseek"));
    case "save_translation_secret": savedTranslationSecrets.add(String(args.provider ?? "deepseek")); return null;
    case "delete_translation_secret": savedTranslationSecrets.delete(String(args.provider ?? "deepseek")); return null;
    case "translate_text":
      translateCalls.push(args);
      if (args.reasoningEffort || args.model === "broken") throw "HTTP 400: unknown parameter";
      return "你好";
    case "detect_local_models": return [{ server: "ollama", baseUrl: "http://127.0.0.1:11434/v1", models: ["qwen3:8b", "llama3.2:3b"] }];
    case "list_provider_models":
      listProviderModelsCalls.push(args);
      if (args.baseUrl === "https://broken.example.com/v1") throw "HTTP 401: invalid api key";
      if (args.baseUrl === "https://empty.example.com/v1") return [];
      return ["deepseek-r1", "gpt-4.1-mini"];
    case "has_apple_music_token": return false;
    case "set_translation_shortcut": return args.shortcut;
    case "updater_configured": return demoUpdate;
    case "plugin:app|version": return demoUpdate ? DEMO_CURRENT_VERSION : "0.0.0-test";
    case "updater_state":
    case "updater_check":
    case "updater_keep_channel": case "updater_rollback_switch": case "updater_rollback_undo": case "updater_rollback_undone":
    case "updater_install":
    case "updater_notify":
    case "updater_download":
    case "updater_rollback_prepare":
    case "updater_rollback_install":
    case "updater_metered":
    case "updater_diagnostics": return updateRuntimeMock(command, args, demoUpdate);
    case "get_cached_plugin_market": return null;
    case "list_plugin_views": return { views: [], status: [], statusItems: [{ pluginId: "dev.example.todo-sync", pluginName: { "zh-CN": "待办同步示例", en: "Todo sync example" }, itemId: "count" }] };
    case "get_theme_market": return { ...themeMarket, themes: [{ id: "fuyu.midnight", name: { "zh-CN": "午夜蓝", en: "Midnight" }, author: "TixXin", appearance: { islandBackgroundColor: "#0f1a2e", islandCornerRadius: 28 } }, { id: "fuyu.polar", name: { "zh-CN": "极光霜", en: "Polar" }, description: { "zh-CN": "深浅两套配色", en: "Dark and light sets" }, author: "TixXin", appearance: { opacity: 92, dark: { islandBackgroundColor: "#141b26", taskTextColor: "#edf2fa", pulseColor: "#4ee0a0" }, light: { islandBackgroundColor: "#eef3fa", taskTextColor: "#18212e", pulseColor: "#188f59" } } }, { id: "someone.dusk", name: { "zh-CN": "黄昏", en: "Dusk" }, description: { "zh-CN": "一句话", en: "One line" }, author: "someone", appearance: { islandBackgroundColor: "#1b1020", collapsedScale: 1.3 } }] };
    case "get_plugin_market_likes": return { "dev.example.new": { count: 12, url: "https://github.com/TixXin/fuyu-plugins/discussions/9" }, "dev.example.todo-sync": { count: 3, url: "https://github.com/TixXin/fuyu-plugins/discussions/8" } };
    case "get_plugin_market": return {
      indexUrl: "https://raw.githubusercontent.com/TixXin/fuyu-plugins/main/index.json",
      nodeAvailable: false,
      powershellAvailable: true,
      trustedPublishers: [],
      officialPublisher: "TixXin",
      plugins: [
        { id: "dev.example.todo-sync", name: { "zh-CN": "待办同步示例", en: "Todo sync example" }, description: null, version: "1.1.0", apiVersion: 1, minAppVersion: null, author: "Fuyu", homepage: "", permissions: ["todos:read"], runtime: "powershell", download: { url: "https://example.com/a.zip", sha256: "0".repeat(64), size: 1 }, publisher: null, repo: "TixXin/fuyu", categories: ["todos", "productivity"], readme: "# 待办同步\n\n每 **5 分钟**同步一次，见 [文档](https://example.com/docs)。\n\n- 读取待办\n- 写入日志", changelog: "## 1.1.0\n\n- 新增同步间隔设置", installedVersion: "1.0.0", incompatible: null, revoked: null, signedBy: "0123456789abcdef", signingKeyChanged: true },
        { id: "dev.example.new", name: { "zh-CN": "新插件", en: "New plugin" }, description: { "zh-CN": "还没安装。", en: "Not installed yet." }, version: "0.1.0", apiVersion: 1, minAppVersion: null, author: "", homepage: "", permissions: [], runtime: "node", download: { url: "https://example.com/b.zip", sha256: "0".repeat(64), size: 1 }, publisher: "someone-with-a-long-github-name", repo: null, categories: ["developer"], installedVersion: null, incompatible: null, revoked: null, signedBy: null, signingKeyChanged: false, verified: { via: "domain", domain: "plugins.example.com" } },
      ],
    };
    case "list_plugins": {
      const base = { dev: false, platforms: [], webview: false, notificationsMuted: false, windowRules: {}, keybindingConflicts: [], keybindings: {}, optionalPermissions: [], calls: [], sensitive: {}, activation: "startup", activationEvents: [], startupMs: null, resources: null, keepAlive: null, revoked: null, updateAvailable: null, autoUpdated: null, updateFailed: null, preRelease: false, preReleaseAvailable: null, memoryLimitMb: 512, signingKeyChanged: false, authorKey: null };
      return {
      allowThirdParty: true,
      nodeAvailable: false,
      powershellAvailable: true,
      autoUpdate: false,
      trustedPublishers: ["someone"],
      brokenStateBackup: "C:\\Users\\demo\\.fuyu\\plugins.broken-20261114-101500.json",
      pluginsDir: "C:\\Users\\demo\\AppData\\Roaming\\com.tixxin.fuyu\\plugins",
      plugins: [
        { ...base, id: "focusd.local-api", builtin: true, invalidReason: null, name: { "zh-CN": "本地接口", en: "Local API" }, description: { "zh-CN": "让脚本通过 HTTP 读写待办。", en: "Lets scripts read and change todos over HTTP." }, version: "1.0.0", author: "Fuyu", homepage: "", permissions: ["todos:read", "todos:write"], commands: [{ id: "reset-token", title: { "zh-CN": "重新生成令牌", en: "Regenerate token" } }], runtime: "builtin", hasProcess: true, enabled: true, needsApproval: false, status: "running", error: null, log: [], settingsSchema: [{ key: "allowWrite", type: "boolean", title: { "zh-CN": "允许修改", en: "Allow changes" }, default: false }], settings: { allowWrite: false }, info: [{ label: { "zh-CN": "地址", en: "Address" }, value: "http://127.0.0.1:39271/v1", copy: true, secret: false }, { label: { "zh-CN": "访问令牌", en: "Access token" }, value: "", hasValue: true, copy: true, secret: true }] },
        { ...base, activation: "onDemand", activationEvents: ["onCommand:sync-now", "onUri"], sensitive: { uri: "allowed" }, preReleaseAvailable: "1.1.0-beta.1", startupMs: 120, resources: { memoryBytes: 24 * 1024 * 1024, runtimeBytes: 20 * 1024 * 1024, processes: [{ name: "node.exe", memoryBytes: 24 * 1024 * 1024, workingSetBytes: 31 * 1024 * 1024 }], cpuPercent: 0.4, highCpu: false }, id: "dev.example.todo-sync", builtin: false, invalidReason: null, name: { "zh-CN": "待办同步示例", en: "Todo sync example" }, description: { "zh-CN": "每 5 分钟把待办数量写进日志，同步完成后可以在岛上提醒，也可以读取剪贴板里的待办文本并自动拆成多条待办。这段描述故意写长，用来检查两行截断。", en: "Logs the todo count every 5 minutes, can notify on the island after a sync, and can read todo text from the clipboard and split it into several todos. Long on purpose to check the two-line clamp." }, version: "1.0.0", author: "Fuyu", homepage: "https://github.com/TixXin/fuyu", permissions: ["todos:read", "todos:write", "notes:write", "island:notify", "clipboard:read"], commands: [{ id: "sync-now", title: { "zh-CN": "立即同步", en: "Sync now" }, keybinding: "Ctrl+Alt+S" }], runtime: "node", hasProcess: true, enabled: true, needsApproval: false, status: "running", error: null, log: ["started", "3 open todos"], settingsSchema: [{ key: "interval", type: "number", title: { "zh-CN": "同步间隔（分钟）", en: "Sync every (minutes)" }, min: 1, max: 60, default: 5 }, { key: "notify", type: "boolean", title: { "zh-CN": "同步后提醒", en: "Notify after sync" } }], settings: { interval: 5, notify: false }, info: [{ label: { "zh-CN": "上次同步", en: "Last sync" }, value: "10:30", copy: false, secret: false }, { label: { "zh-CN": "令牌", en: "Token" }, value: "", hasValue: true, copy: true, secret: true }] },
        { ...base, id: "broken.plugin", builtin: false, invalidReason: "focusd-plugin.json is not valid: expected value at line 1 column 1", name: null, description: null, version: "", author: "", homepage: "", permissions: [], commands: [], runtime: "none", hasProcess: false, enabled: false, needsApproval: false, status: "stopped", error: null, log: [], settingsSchema: [], settings: {}, info: [] },
      ],
      };
    }
    case "get_plugin_dev_state":
    case "set_plugin_dev_mode":
    case "load_dev_plugin":
    case "forget_dev_plugin":
      return { enabled: true, plugins: [{ id: "me.very-long-plugin-id-to-check-wrapping", path: "D:\code\plugins\a-folder-with-a-rather-long-name\me.very-long-plugin-id-to-check-wrapping" }], recent: [{ id: "dev.focusd.window-demo", path: "E:\Projects\fuyu\plugins\drafts\dev.focusd.window-demo" }], restores: true };
    case "get_plugin_rpc_trace": return [
      { at: Date.now() - 2000, outgoing: true, text: JSON.stringify({ jsonrpc: "2.0", method: "initialize", params: { apiVersion: 2, pluginId: "me.very-long-plugin-id-to-check-wrapping", settings: { repo: "a/b" } } }) },
      { at: Date.now() - 1000, outgoing: false, text: '{"jsonrpc":"2.0","id":1,"method":"view.update","params":{"viewId":"main","model":{"items":[]}}}' },
    ];
    case "list_ssh_hosts": return ["devbox", "nas"]; case "get_agent_remote_hosts": return [{ host: "devbox", fetchedAt: 0, error: null, fetching: false }];
    case "get_agent_hooks_state": return { codex: "notInstalled", claudeCode: claudeUsageState.hooks, scriptsOutdated: false };
    case "get_agent_usage": case "refresh_claude_usage": return claudeUsageMock(command); case "list_agent_sessions": return [];
    case "get_codex_usage": return { updatedAt: Date.now(), plan: "Plus", source: "codex", fiveHour: { name: "", used: 8, resetsAt: null }, sevenDay: { name: "", used: 16, resetsAt: Date.now() + 23 * 86_400_000 + 1_800_000 }, models: [] };
    case "get_antigravity_usage": return { updatedAt: Date.now(), plan: null, source: "antigravity", fiveHour: null, sevenDay: null, models: [{ name: "Gemini 3 Pro", used: 30, resetsAt: Date.now() + 4 * 3_600_000 + 1_800_000 }] };
    case "get_official_reset_feed": return { events: [], checkedAt: null, lastOkAt: null, source: null, error: null };
    case "check_official_reset_feed": return { snapshot: { events: [], checkedAt: Date.now(), lastOkAt: Date.now(), source: "allresets.com", error: null }, freshEvents: [], baselineInitialized: true };
    case "get_hover_usage": return args.provider === "workbuddy" ? { provider: "workbuddy", updatedAt: Date.now(), source: null, available: true, credits: { today: 1240, sevenDay: 8930, total: 20000, totalTokens: 0, sessions: 3 }, wallets: [], ...(workbuddyState.editions ? { editions: workbuddyState.editions } : {}), error: null } : null; case "get_workbuddy_balance": return workbuddyState.answer;
    case "get_agent_cost": return {
      claude: { fiveHour: 6.4, blockStart: Date.now() - 3_600_000, blockEnd: Date.now() + 4 * 3_600_000, today: 12.35, week: 88.2, unpriced: [] },
      codex: { fiveHour: 0, blockStart: null, blockEnd: null, today: 0.42, week: 6.08, unpriced: ["gpt-9-preview"] },
      breakdown: {
        byProject: [
          { key: "e:/projects/fuyu", label: "fuyu", path: "E:/Projects/fuyu", today: 9.8, week: 56.4 },
          { key: "e:/projects/super-long-enterprise-monorepo-workspace-name-for-ellipsis-check", label: "super-long-enterprise-monorepo-workspace-name-for-ellipsis-check", path: "E:/Projects/super-long-enterprise-monorepo-workspace-name-for-ellipsis-check", today: 2.97, week: 25.88 },
          { key: "e:/projects/legacy-archive", label: "legacy-archive", path: "E:/Projects/legacy-archive", today: 0, week: 12.0 },
        ],
        byModel: [
          { key: "claude-opus-5-5", label: "claude-opus-5-5", today: 10.2, week: 74.1 },
          { key: "claude-haiku-5-5", label: "claude-haiku-5-5", today: 2.15, week: 14.1 },
          { key: "gpt-5.6-terra", label: "gpt-5.6-terra", today: 0.42, week: 6.08 },
        ],
      },
      dayStart: Date.now() - 3_600_000,
      weekStart: Date.now() - 3 * 86_400_000,
      readAt: Date.now(),
      pricesUpdatedAt: Date.UTC(2026, 10, 30),
    };
    case "get_relay_key": return args.provider === "openrouter" ? { saved: true, url: null, hasRefresh: false } : { saved: false, url: null, hasRefresh: false };
    case "set_relay_key": return Boolean(args.key);
    case "uninstall_agent_status_hooks": return { removedAt: 1700000000000, remotes: [] };
    case "install_agent_status_hooks": return { scriptsDir: "C:\\Users\\demo\\.fuyu", statusPath: "", installedAt: 1700000000000, remotes: [], dshBridge: null };
    case "install_agent_hooks": return { results: (args.providers as string[]).map((provider) => ({ provider, error: null })), dshBridge: null };
    case "list_sound_packs": return [{ id: "chimes-1", name: "Chimes", author: "Ann", license: "CC0-1.0", sounds: { complete: "complete.wav", error: "error.wav" } }];
    case "list_custom_fonts": return [];
    case "list_system_fonts": return [{ family: "Microsoft YaHei", localName: "微软雅黑" }, { family: "Arial", localName: null }];
    case "open_custom_fonts_folder": return null;
    case "get_v2_plugin_migration":
    case "dismiss_v2_plugin_migration":
      return { official: [], other: [], islandPending: false, settingsPending: false };
    case "get_running_apps": return [{ process: "notepad.exe", name: "notepad.exe" }, { process: "A-Very-Long-Player-Name-Win64-Shipping.exe", name: "A Player With A Very Long Name That Does Not Fit On One Line" }];
    case "get_recent_foreground_apps": return [{ process: "cs2.exe", name: "Counter-Strike 2" }, { process: "obs64.exe", name: "OBS Studio" }, { process: "notepad.exe", name: "notepad.exe" }];
    case "get_app_usage":
      return [{ pid: 100, kind: "main", cpuMs: 1000, memoryBytes: 40 * 1024 * 1024 }, { pid: 101, kind: "webview", cpuMs: 5000, memoryBytes: 150 * 1024 * 1024 }];
    case "get_network_proxy":
      return { mode: "system", scheme: "http", host: "", port: null, username: "", hasPassword: false, bypass: "", systemProxy: "http://127.0.0.1:7890", systemPac: null, systemWpad: false };
    case "save_network_proxy": {
      const input = (args.input ?? {}) as Record<string, unknown>;
      return { mode: String(input.mode ?? "system"), scheme: String(input.scheme ?? "http"), host: String(input.host ?? ""), port: typeof input.port === "number" ? input.port : null, username: String(input.username ?? ""), hasPassword: Boolean(input.password), bypass: String(input.bypass ?? ""), systemProxy: "http://127.0.0.1:7890", systemPac: null, systemWpad: false };
    }
    case "test_network_proxy":
      return { ok: true, latencyMs: 42, target: "https://raw.githubusercontent.com/TixXin/fuyu-plugins/main/index.v3.json", via: "http://127.0.0.1:7890" };
    case "get_github_mirrors":
    case "save_github_mirrors":
    case "probe_github_mirrors":
      return githubMirrorsMock(command, args);
    case "get_agent_config_dirs":
    case "set_agent_config_dir":
    case "reset_agent_config_dirs":
      return agentConfigDirsMock(command, args);
    default: return mobileNewSessionMock(command, args) ?? systemPermissionsMock(command, args) ?? null;
  }
}, { shouldMockEvents: true });
mockWindows("settings");
export const islandEntries: { event: string; payload: unknown }[] = [];
export const islandWindow = { open: true };
type Invoke = (command: string, args?: unknown, options?: unknown) => Promise<unknown>;
const internals = (window as unknown as { __TAURI_INTERNALS__: { invoke: Invoke } }).__TAURI_INTERNALS__;
const mockedInvoke = internals.invoke;
internals.invoke = (command, args, options) => {
  if (command !== "open_island_entry") return mockedInvoke(command, args, options);
  islandEntries.push(args as { event: string; payload: unknown });
  return Promise.resolve(islandWindow.open);
};

function mcpSetup(added: string | null) {
  const home = "C:\\Users\\demo";
  return {
    command: "C:\\Program Files\\Fuyu\\bin\\fuyu.exe",
    clients: [
      { client: "claudeCode", configPath: `${home}\\.claude.json`, detected: true, state: "installed" },
      { client: "codex", configPath: `${home}\\.codex\\config.toml`, detected: true, state: added === "codex" ? "installed" : "other" },
      { client: "cursor", configPath: `${home}\\.cursor\\mcp.json`, detected: false, state: added === "cursor" ? "installed" : "missing" },
    ],
  };
}
