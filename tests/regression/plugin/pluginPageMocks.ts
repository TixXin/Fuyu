import type { HostNodeTried } from "../../../src/desktop/ui/features/plugin-kernel/types";
import { mockIPC } from "@tauri-apps/api/mocks";
import { commandsV1, marketV1, pluginConfigV1, pluginWindowsV1, type CommandItem, type InstalledPluginReach, type MarketAutoUpdated, type MarketAutoUpdatePause, type MarketBundleInstallResult, type MarketCatalogPlugin, type MarketInspectedPackage, type MarketInstallProgress, type MarketPluginDetails, type MarketSourceView, type MarketVersionCandidate, type PluginConfigValues, type PluginWindowRules } from "@fuyu/plugin-services";
import { LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import type { HostNodeStatus } from "../../../src/desktop/ui/features/plugin-kernel/api";
import type { HostInfo, PluginStatus } from "../../../src/desktop/ui/windows/settings/usePluginHostStatus";
import { ICON_SVG } from "./pluginMarketFixtures";
import { marketActionMethods, marketActions } from "./marketActionMocks";

export const locale = location.pathname.includes("-en") ? "en" : "zh-CN";
const savedLocale = localStorage.getItem(LOCALE_STORAGE_KEY);
localStorage.setItem(LOCALE_STORAGE_KEY, locale);
window.addEventListener("beforeunload", () => {
  if (savedLocale === null) localStorage.removeItem(LOCALE_STORAGE_KEY);
  else localStorage.setItem(LOCALE_STORAGE_KEY, savedLocale);
});
Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true, isTauri: true });

export const MB = 1024 * 1024;
const catalog = (await import("../../../src/desktop/ui/features/builtins.json")).default as { plugins: { id: string; kind: "builtin" | "essential" }[] };
export const ipc = {
  usageFrozen: false,
  builtins: catalog.plugins.map(({ id, kind }) => ({ id, kind, enabled: id !== "todos", background: [] as { name: string; registered: boolean; running: boolean }[], config: {} })),
  calls: [] as string[],
  migrationPending: false,
  pendingPackage: null as { fileName: string; base64: string } | null,
  pendingMarketInstall: null as string | null,
  node: null as HostNodeStatus | null,
  nodeArchive: {
    version: "26.13.1",
    fileName: "node-v26.13.1-win-x64.zip",
    extension: "zip" as const,
    sha256: "e2edda75bfb089654705cf65a13b58933bfd5f57148e8ebda916f58a2474f1f7",
    urls: [
      "https://nodejs.org/dist/v26.13.1/node-v26.13.1-win-x64.zip",
      "https://cdn.npmmirror.com/binaries/node/v26.13.1/node-v26.13.1-win-x64.zip",
      "https://mirrors.cloud.tencent.com/nodejs-release/v26.13.1/node-v26.13.1-win-x64.zip",
    ],
  },
  pickedNodeArchive: null as string | null,
  importNodeError: null as unknown,
  systemGrants: [] as { pluginId: string; scopes: string[]; updatedAt: number }[],
  refuseGrantFor: null as string | null,
  approvalGrantsFail: false,
  shellIntegration: { supported: true, active: false, extensions: [] as string[] },
};

const migration = () => ({
  official: [
    { v2Id: "dev.focusd.weather", v3Id: "@fuyu/weather", title: { "zh-CN": "天气", en: "Weather" }, enabledInV2: true, configMigrated: true, installedInV3: true, registeredInYml: true },
    { v2Id: "dev.focusd.countdown", v3Id: "@fuyu/countdown", title: { "zh-CN": "倒数日", en: "Countdown" }, enabledInV2: true, configMigrated: false, installedInV3: false, registeredInYml: false },
  ],
  other: [
    { id: "io.github.someone.battery", title: { "zh-CN": "电量", en: "Battery" }, enabledInV2: true, v3Id: "@someone/battery", state: "switched" },
    { id: "io.github.someone.timesync", title: { "zh-CN": "对时", en: "Time sync" }, enabledInV2: true, v3Id: "@someone/timesync", state: "listed" },
    { id: "com.example.custom", title: { "zh-CN": "自定义小插件", en: "Custom gadget" }, enabledInV2: true, v3Id: null, state: "unlisted" },
  ],
  islandPending: false,
  settingsPending: ipc.migrationPending,
});

mockIPC((command, payload) => {
  const args = (payload ?? {}) as Record<string, unknown>;
  if (command === "get_builtin_plugins") return ipc.builtins;
  if (command === "set_builtin_plugin_enabled") {
    ipc.calls.push(`builtin:${String(args.id)}=${String(args.enabled)}`);
    ipc.builtins = ipc.builtins.map((plugin) => (plugin.id === args.id ? { ...plugin, enabled: Boolean(args.enabled) } : plugin));
    return ipc.builtins;
  }
  if (command === "get_plugin_host_memory") return { pid: 4242, bytes: 25.2 * MB, measure: "private-working-set" };
  if (command === "get_app_usage") {
    if (ipc.usageFrozen) return new Promise(() => {});
    return [
      { pid: 100, kind: "main", cpuMs: 1000, memoryBytes: 40 * MB },
      { pid: 101, kind: "webview", cpuMs: 5000, memoryBytes: 150 * MB },
      { pid: 102, kind: "webview", cpuMs: 200, memoryBytes: 90 * MB },
      { pid: 103, kind: "other", cpuMs: 300, memoryBytes: 60 * MB },
    ];
  }
  if (command === "get_plugin_system_grants") return ipc.systemGrants;
  if (command === "set_plugin_system_grant") {
    ipc.calls.push(`grant:${String(args.pluginId)}:${String(args.scope)}=${String(args.granted)}`);
    if (args.pluginId === ipc.refuseGrantFor) throw new Error("the grant file is read-only");
    return { pluginId: args.pluginId, scopes: [args.scope], updatedAt: 1 };
  }
  if (command === "get_plugin_approval_grants" && ipc.approvalGrantsFail) throw new Error("the approvals file is unreadable");
  if (command === "set_plugin_approval_grant") return (ipc.calls.push(`approval:${String(args.pluginId)}=${String(args.level)}`), { pluginId: args.pluginId, level: args.level, updatedAt: 1 });
  if (command === "exit_plugin_safe_mode") return (ipc.calls.push("leave-safe"), true);
  if (command === "get_plugin_host_connection") return { enabled: true, port: 1, token: "t", generation: 1, safeMode: null, node: ipc.node };
  if (command === "retry_plugin_host_node") return (ipc.calls.push("retry-node"), true);
  if (command === "get_plugin_host_node_archive") return ipc.nodeArchive;
  if (command === "plugin:dialog|open") return ipc.pickedNodeArchive;
  if (command === "import_plugin_host_node") {
    ipc.calls.push(`import-node:${String(args.path)}`);
    if (ipc.importNodeError) throw ipc.importNodeError;
    return true;
  }
  if (command === "get_platform_support") return { os: "windows", unsupported: [], devBuild: false };
  if (command === "shell_integration_status") return { ...ipc.shellIntegration };
  if (command === "get_v2_plugin_migration") return migration();
  if (command === "dismiss_v2_plugin_migration") return (ipc.calls.push(`dismiss:${String(args.target)}`), ipc.migrationPending = false, migration());
  if (command === "take_pending_plugin_package") {
    const taken = ipc.pendingPackage;
    ipc.pendingPackage = null;
    return taken;
  }
  if (command === "take_pending_plugin_packages") {
    const taken = ipc.pendingPackage ? [ipc.pendingPackage] : [];
    ipc.pendingPackage = null;
    return taken;
  }
  if (command === "take_pending_market_install") {
    const taken = ipc.pendingMarketInstall;
    ipc.pendingMarketInstall = null;
    return taken;
  }
  if (command === "open_plugin_try_window") return (ipc.calls.push(`try-window:${String(args.id)}:${String(args.theme)}:${String(args.title)}`), "plugin-try-1");
  if (command === "close_plugin_try_window") return (ipc.calls.push("try-window:close"), null);
  if (command === "plugin:opener|open_url") return (ipc.calls.push(`open:${String(args.url)}`), null);
  if (command === "open_island_entry") return (ipc.calls.push(`island:${String(args.event)}:${JSON.stringify(args.payload)}`), true);
  if (command === "plugin:event|emit_to") return (ipc.calls.push(`emit:${String(args.event)}:${JSON.stringify(args.payload)}`), null);
  return null;
});

const { windowServices } = await import("../../../src/desktop/ui/features/plugin-kernel/services");
export { windowServices };

const loc = (zh: string, en: string) => ({ "zh-CN": zh, en });
export const REASON = {
  shady: loc("会把剪贴板内容上传到作者的服务器", "Uploads clipboard contents to the author's server"),
  sketchy: loc("0.5.0 在部分电脑上会反复重连，占用网络", "0.5.0 keeps reconnecting on some computers and eats bandwidth"),
};
const candidate = (version: string, official: boolean, fresh = false): MarketVersionCandidate => ({
  version, sha256: "a".repeat(64), size: 2048, publishedAt: "2026-11-18T00:00:00Z", fresh,
  confirmation: { unreviewed: false, official, displayName: loc("", ""), description: loc("", ""), network: official ? ["api.open-meteo.com"] : [], nodeApis: official ? [] : ["node:crypto"], provides: [], replaces: [], slots: ["island.page/v1"] },
} as MarketVersionCandidate);
const entry = (name: string, zh: string, en: string, dz: string, de: string, more: Partial<MarketCatalogPlugin> = {}): MarketCatalogPlugin => {
  const official = name.startsWith("@fuyu/");
  return {
    name, official, publisher: { github: official ? "TixXin" : name.split("/")[0].slice(1), official },
    displayName: loc(zh, en), description: loc(dz, de), categories: ["utilities"],
    installedVersion: null, enabled: false, source: null, revoked: false,
    install: candidate("1.0.0", official), manual: null, autoUpdate: null, ...more,
  } as MarketCatalogPlugin;
};

export const market = {
  manualAllowed: false,
  calls: [] as string[],
  installed: { "@fuyu/weather": "1.2.0", "@fuyu/pomodoro": "1.0.0", "@someone/clock": "2.0.0", "@someone/shady": "0.3.0" } as Record<string, string>,
  revokeOnEnable: null as string | null,
  revocationCases: false,
  details: {} as Record<string, MarketPluginDetails>,
  media: {} as Record<string, string>,
  tries: {} as Record<string, { id: string; version: string }>,
  inspected: null as MarketInspectedPackage | null,
  autoUpdated: null as MarketAutoUpdated | null,
  autoUpdatePaused: [] as MarketAutoUpdatePause[],
  revocationWarning: null as MarketAutoUpdatePause["reason"] | null,
  reach: false,
  manualInstalled: {} as Record<string, string>,
  bundleResults: [] as MarketBundleInstallResult[],
  installProgress: [] as Omit<MarketInstallProgress, "name">[],
  installHold: null as Promise<void> | null,
  sources: [] as MarketSourceView[],
  extraPlugins: [] as MarketCatalogPlugin[],
  stagedMigrations: false as boolean | string,
};
export const TEAM = { id: "team-0123456789abcdef", keyId: "0123456789abcdef", fingerprint: "0123 4567 89ab cdef" };
const OFFICIAL_SOURCE: MarketSourceView = { id: "official", name: "official", official: true, status: "ok", error: null, serial: 1, updatedAt: null, pluginCount: 8, ignored: [] };
export const REACH: Record<string, InstalledPluginReach> = {
  "@fuyu/weather": { slots: ["island.page/v1", "island.collapsed/v1", "settings.section/v1"], services: ["messages/v1"], config: true },
  "@fuyu/pomodoro": { slots: ["island.page/v1", "island.collapsed/v1", "plugin-window.view/v1"], services: ["timers/v1", "island.surface/v1"], config: false },
  "@someone/clock": { slots: ["island.collapsed/v1"], services: [], config: false },
  "@me/gadget": { slots: ["island.page/v1"], services: [], config: true },
};
const STAGED_BASE_DESKTOP = {
  id: "@fuyu/base-desktop-widgets",
  version: "1.0.0",
  source: "market" as const,
  enabled: true,
  pendingBuiltinMigration: { builtinId: "desktop-widgets", phase: "stage1-verified" as const },
  displayName: loc("桌面组件", "Desktop widgets"),
  description: loc("把小组件固定在桌面壁纸上方", "Pin widget cards onto your desktop wallpaper"),
  reach: { slots: ["settings.section/v1"], services: ["desktop.canvas/v1"], config: false },
};
const stagedPhase = () => (typeof market.stagedMigrations === "string" ? market.stagedMigrations : "stage1-verified");
const installedList = () => market.reach
  ? [
    ...Object.entries(market.installed).map(([id, version]) => ({ id, version, source: "market" as const, enabled: true })),
    ...Object.entries(market.manualInstalled).map(([id, version]) => ({ id, version, source: "manual" as const, enabled: false })),
    ...(market.stagedMigrations ? [{ ...STAGED_BASE_DESKTOP, pendingBuiltinMigration: { builtinId: "desktop-widgets", phase: stagedPhase() } }] : []),
  ].map((item) => (REACH[item.id] ? { ...item, reach: REACH[item.id] } : item))
  : [];
const marketPlugins = (): MarketCatalogPlugin[] => {
  const with_ = (plugin: MarketCatalogPlugin): MarketCatalogPlugin => {
    const manual = market.manualInstalled[plugin.name] ?? null;
    const installedVersion = market.installed[plugin.name] ?? manual;
    return { ...plugin, installedVersion, enabled: Boolean(installedVersion), source: manual ? "manual" as const : installedVersion ? "market" as const : null };
  };
  const cases = market.revocationCases ? [
    entry("@someone/sketchy", "剪贴板同步", "Clipboard sync", "在几台电脑之间同步剪贴板", "Syncs the clipboard between computers", { install: candidate("0.5.1", false), manual: candidate("0.5.1", false), revocation: { level: "warn", reasons: [REASON.sketchy] } }),
    entry("@someone/translator", "划词翻译", "Selection translator", "选中文字就翻译", "Translates the text you select", {
      install: candidate("1.1.0", false), manual: candidate("1.1.0", false),
      autoUpdateHeld: { version: "1.1.0", reason: "new-capabilities", newCapabilities: { network: ["api.deepl.com"], nodeApis: ["node:child_process"], replaces: ["translator/v1"] } },
    }),
  ] : [];
  return [
    entry("@fuyu/weather", "天气", "Weather", "在岛上看实时气温和逐小时预报", "Live temperature and an hourly forecast on the island", { icon: ICON_SVG, install: candidate("1.2.0", true) }),
    entry("@fuyu/pomodoro", "番茄钟", "Pomodoro", "专注 25 分钟，休息 5 分钟", "Focus for 25 minutes, rest for 5", { install: candidate("1.1.0", true), autoUpdate: candidate("1.1.0", true) }),
    entry("@someone/clock", "世界时钟", "World clock", "收起时显示另一个时区的时间", "Shows another time zone while collapsed", { install: candidate("2.0.0", false) }),
    entry("@someone/shady", "可疑插件", "Shady plugin", "已被市场撤下", "Pulled from the market", { revoked: true, revocation: { level: "disable", reasons: [REASON.shady] } }),
    entry("@someone/stocks", "股票行情", "Stock ticker", "自选股涨跌一眼看到", "Your watchlist at a glance", { install: candidate("1.0.0", false) }),
    entry("@fuyu/countdown", "倒数日", "Countdown", "离重要的日子还有几天", "Days left until the dates that matter"),
    entry("@someone/notes", "便签", "Sticky notes", "随手记一句", "Jot a line down", { install: candidate("0.9.0", false, true) }),
    { ...entry("@someone/old", "旧插件", "Old plugin", "版本不够", "Too old"), install: null, blocked: { reason: "engines" as const, range: ">=9.0.0" } },
    ...cases,
    ...(market.manualInstalled["@me/gadget"] ? [entry("@me/gadget", "小工具", "Gadget", "试验用的小工具", "A gadget for trying things", { install: candidate("0.1.0", false) })] : []),
  ].map(with_).concat(
    market.stagedMigrations
      ? [entry("@fuyu/base-desktop-widgets", "桌面组件", "Desktop widgets", "把小组件固定在桌面壁纸上方", "Pin widget cards onto your desktop wallpaper", {
          installedVersion: "1.0.0", enabled: true, source: "market", pendingBuiltinMigration: { builtinId: "desktop-widgets", phase: stagedPhase() },
        })]
      : [],
  );
};
export const marketSnapshot = () => ({ plugins: [...marketPlugins(), ...market.extraPlugins], sources: [OFFICIAL_SOURCE, ...market.sources], installed: installedList(), updatedAt: null, manualAllowed: market.manualAllowed, error: null, autoUpdated: market.autoUpdated, autoUpdatePaused: market.autoUpdatePaused, revocationWarning: market.revocationWarning, ...(marketActions.list.length > 0 ? { actions: marketActions.list, actionsAvailable: marketActions.available } : {}) });
let emitMarket: () => void = () => {};
const marketProvider = windowServices.provide(marketV1, {
  catalog: () => marketSnapshot(),
  refresh: () => (market.calls.push("refresh"), marketSnapshot()),
  ...marketActionMethods,
  details: ({ name }) => market.details[name] ?? ({
    name, displayName: loc("天气", "Weather"), description: loc("天气预报", "Forecast"),
    official: name.startsWith("@fuyu/"), publisherName: "TixXin", author: "TixXin", license: "MIT",
    homepage: null, repository: "https://github.com/TixXin/fuyu-plugins", bugs: null, funding: null,
    keywords: [], categories: ["utilities"], platforms: ["win32", "darwin"], preview: false, likes: 42,
    installedVersion: market.installed[name] ?? null, latestVersion: "1.2.0",
    readme: "### Hourly forecast\nLive temperature on the island.", changelog: "### 1.2.0\nFaster refresh.",
    screenshots: [], try: false, commands: [{ id: "refresh", title: loc("刷新天气", "Refresh weather"), keybinding: "Alt+W" }],
    slots: ["island.page/v1"], provides: [], replaces: [], network: ["api.open-meteo.com"], nodeApis: ["node:fs"], requires: {},
    inject: { required: ["commands", "messages/v1"], optional: ["system-context/v1"] }, permissions: ["system:read", "system:power"],
    versions: [{ version: "1.2.0", publishedAt: "2026-11-18T00:00:00Z", size: 2048, reviewed: true, urgent: false, enginesFuyu: ">=0.9.0" }],
  }),
  media: ({ url }) => ({ url, data: market.media[url] ?? null }),
  tryPackage: ({ name }) => (market.calls.push(`try:${name}`), market.tries[name] ?? null),
  inspectPackage: () => (market.calls.push("inspect"), market.inspected ?? { id: "@me/gadget", version: "0.1.0", sha256: "b".repeat(64), source: "manual" as const, confirmation: { ...candidate("0.1.0", false).confirmation, unreviewed: true, displayName: loc("小工具", "Gadget") } }),
  inspectPackages: ({ files }) => {
    market.calls.push(`inspectPackages:${files.length}`);
    const base = market.inspected ?? { id: "@me/gadget", version: "0.1.0", sha256: "b".repeat(64), confirmation: { ...candidate("0.1.0", false).confirmation, unreviewed: true, displayName: loc("小工具", "Gadget") } };
    const items = files.map((file, index) => ({
      index,
      fileName: file.fileName ?? `package-${index + 1}.fuyu`,
      ok: true as const,
      id: base.id,
      version: base.version,
      sha256: base.sha256,
      signature: base.signature ?? { status: "missing" as const, role: null, keyId: null, officialScope: false, blocked: false, problems: [] },
      confirmation: base.confirmation,
      missingDependencies: [],
      satisfiedByBatch: [],
    }));
    return { items, order: items.map((item) => item.id), missingDependencies: [], duplicates: [], cycles: [], canInstallAll: true };
  },
  installMarket: async ({ name, version }) => {
    market.calls.push(`install:${name}@${version ?? ""}`);
    const sendProgress = () => { for (const event of market.installProgress) marketProvider.emit("installProgress", { ...event, name }); };
    sendProgress();
    if (market.installHold) {
      const timer = setInterval(sendProgress, 30);
      await market.installHold.finally(() => clearInterval(timer));
    }
    market.installed[name] = version ?? "1.0.0";
    emitMarket();
    return { id: name, version: version ?? "1.0.0", source: "market" as const, sha256: "a".repeat(64), confirmation: candidate("1.0.0", true).confirmation };
  },
  installBundle: ({ id }) => (market.calls.push(`installBundle:${id}`), market.bundleResults.shift() ?? { id, installed: [], failed: [] }),
  installFile: ({ expectedSha256 }) => (market.calls.push(`installFile:${expectedSha256 ?? ""}`), { id: "@me/gadget", version: "0.1.0", source: "manual" as const, sha256: "b".repeat(64), confirmation: candidate("0.1.0", false).confirmation }),
  installFiles: ({ files }) => {
    market.calls.push(`installFiles:${files.length}`);
    return {
      installed: files.map(() => ({ id: "@me/gadget", version: "0.1.0", source: "manual" as const, sha256: "b".repeat(64), confirmation: candidate("0.1.0", false).confirmation, missingDependencies: [] })),
      failed: [],
      missingDependencies: [],
    };
  },
  dismissAutoUpdated: ({ at }) => {
    market.calls.push(`dismissAutoUpdated:${at}`);
    if (market.autoUpdated && market.autoUpdated.at <= at) market.autoUpdated = null;
    emitMarket();
    return { dismissed: true as const };
  },
  inspectSource: (params) => {
    market.calls.push(`inspectSource:${params.indexUrl}`);
    if (!params.indexUrl.startsWith("https://")) throw Object.assign(new Error("indexUrl must use https"), { code: "source-insecure" });
    return { id: TEAM.id, name: params.name, indexUrl: params.indexUrl, revokedUrl: params.revokedUrl ?? null, index: { keyId: TEAM.keyId, publicKey: params.indexPublicKey, fingerprint: TEAM.fingerprint }, revocation: null };
  },
  addSource: ({ name, indexUrl, confirmKeyId }) => {
    market.calls.push(`addSource:${name}:${confirmKeyId}`);
    market.sources.push({ id: TEAM.id, name, official: false, indexUrl, revokedUrl: null, keyId: confirmKeyId, status: "ok", error: null, serial: 1, updatedAt: Date.UTC(2026, 11, 11), pluginCount: 2, ignored: [{ name: "@fuyu/weather", reason: "official-name" }] });
    emitMarket();
    return { id: TEAM.id, loaded: true };
  },
  removeSource: ({ id }) => {
    market.calls.push(`removeSource:${id}`);
    market.sources = market.sources.filter((source) => source.id !== id);
    emitMarket();
    return { id, removed: true as const, installed: [] };
  },
  refreshSource: ({ id }) => (market.calls.push(`refreshSource:${id}`), { id, ok: true, error: null }),
  setBeta: ({ name, enabled }) => (market.calls.push(`beta:${name}=${enabled}`), { name, enabled }),
  errorReports: () => ({ enabled: false, endpoint: "", count: 0, lastAt: null }),
  setErrorReports: ({ enabled, endpoint }) => ({ enabled: enabled ?? false, endpoint: endpoint ?? "", count: 0, lastAt: null }),
  exportErrorReports: () => ({ text: "", count: 0 }),
  clearErrorReports: () => ({ enabled: false, endpoint: "", count: 0, lastAt: null }),
  setManualAllowed: ({ allowed }) => (market.manualAllowed = allowed, market.calls.push(`manual:${allowed}`), emitMarket(), { manualAllowed: allowed }),
  setEnabled: ({ id, enabled }) => {
    market.calls.push(`enabled:${id}=${enabled}`);
    if (enabled && id === market.revokeOnEnable) throw Object.assign(new Error(`${id} has been revoked and cannot be turned on`), { code: "revoked", data: { reasons: [REASON.shady] } });
    return { id, enabled };
  },
  uninstall: ({ id, removeData }) => (market.calls.push(`uninstall:${id}:${Boolean(removeData)}`), { id, removed: true as const }),
});
emitMarket = () => marketProvider.emit("changed", {});

export const schema = {
  type: "object" as const,
  properties: {
    autoRefresh: { type: "boolean" as const, title: loc("自动刷新", "Auto refresh"), default: true },
    unit: { type: "string" as const, title: loc("单位", "Unit"), enum: ["celsius", "fahrenheit"], default: "celsius" },
  },
};
const defaults: PluginConfigValues = { autoRefresh: true, unit: "celsius" };
let values: PluginConfigValues = { ...defaults };
export const configCalls: string[] = [];
export const otherConfigs: Record<string, PluginConfigValues> = {};
export const keyHolders = new Set<string>();
export const refusedFields = new Set<string>();
const refuse = (patch: PluginConfigValues) => {
  if (Object.keys(patch).some((key) => refusedFields.has(key))) throw new Error("disk full");
};
windowServices.provide(pluginConfigV1, {
  list: () => ({ items: [] }),
  get: ({ id }) => ({ ...(id === "@fuyu/weather" ? { id, schema, values: { ...values }, defaults } : { id, schema: null, values: { ...otherConfigs[id] }, defaults: {} }), hasSecrets: keyHolders.has(id) }),
  set: ({ id, values: patch }) => (refuse(patch), values = { ...values, ...patch }, configCalls.push(`set:${id}:${JSON.stringify(patch)}`), { id, schema, values: { ...values }, defaults }),
  reset: ({ id }) => (values = { ...defaults }, configCalls.push(`reset:${id}`), { id, schema, values: { ...values }, defaults }),
  setSecret: ({ id }) => (configCalls.push(`secret:${id}`), { id, schema, values: { ...values }, defaults }),
  readRaw: ({ id }) => ({ id, raw: id === "@fuyu/weather" ? { ...values } : {}, ignoredKeys: [] }),
});
let rules: PluginWindowRules = { disallowAlwaysOnTop: false, disallowClickThrough: false, hideAll: false };
windowServices.provide(pluginWindowsV1, {
  getRules: () => ({ ...rules }),
  setRules: ({ id, ...patch }) => (rules = { ...rules, ...patch }, configCalls.push(`rules:${id}:${JSON.stringify(patch)}`), { ...rules }),
  list: () => ({ items: [] }),
});
const commands: CommandItem[] = [
  { pluginId: "@fuyu/weather", pluginName: loc("天气", "Weather"), id: "refresh", title: loc("刷新天气", "Refresh weather"), defaultKeybinding: "Alt+W", keybinding: "Alt+W", active: true, conflicts: [] },
  { pluginId: "@fuyu/weather", pluginName: loc("天气", "Weather"), id: "toggle-unit", title: loc("切换单位", "Switch unit"), defaultKeybinding: null, keybinding: null, active: true, conflicts: [] },
];
windowServices.provide(commandsV1, {
  list: () => ({ items: commands }),
  run: () => null,
  setKeybinding: () => ({ items: commands }),
  view: () => {
    throw new Error("no command views here");
  },
  action: () => {
    throw new Error("no command views here");
  },
  closeView: () => ({ closed: false }),
});

const usage = (more: Partial<NonNullable<PluginStatus["usage"]>> = {}) => ({ cpuMs: 4.2, calls: 12, applyMs: 0.4, timers: 1, listeners: 2, services: 0, clients: 1, errors: 0, ...more });
export const PLUGIN = {
  weather: { id: "@fuyu/weather", name: "Weather", state: "running", kind: "third-party", source: "market", usage: usage({ cpuMs: 12.5, calls: 40 }) },
  clock: { id: "@someone/clock", name: "Clock", state: "running", kind: "third-party", source: "market", usage: usage() },
  gadget: { id: "@me/gadget", name: "Gadget", state: "disabled", kind: "third-party", source: "manual" },
  local: { id: "my-local-tool", name: "./my-local-tool/index.mjs", state: "running", kind: "third-party", source: "file", usage: usage() },
  hello: { id: "hello", name: "hello", state: "running", kind: "third-party", source: "dev", usage: usage() },
  counter: { id: "counter", name: "./counter.mjs", state: "running", kind: "builtin", usage: usage() },
  pomodoro: { id: "@fuyu/pomodoro", name: "Pomodoro", state: "running", kind: "third-party", source: "market", usage: usage() },
  feeds: { id: "@someone/feeds", name: "RSS feeds", state: "failed", kind: "third-party", source: "market", error: "TypeError: Cannot read properties of undefined (reading 'items')\n    at parse (feeds.mjs:42:17)\n    at refresh (feeds.mjs:12:3)", usage: usage({ errors: 1 }) },
  flaky: { id: "@someone/flaky-plugin-with-a-really-long-identifier-that-should-not-overflow", name: "Flaky", state: "auto-disabled", kind: "third-party", source: "market", blocked: { by: "errors", errors: 5, windowMs: 60000 }, lastError: { at: 1, text: "Error: flaky broke\n    at apply (flaky.mjs:3:11)" }, usage: usage({ errors: 5 }) },
  todoSync: { id: "@someone/todo-sync", name: "Todo sync", state: "waiting", kind: "third-party", source: "market", waitingFor: ["todos/v1"], usage: usage({ applyMs: null }) },
  shady: { id: "@someone/shady", name: "Shady", state: "disabled", kind: "third-party", source: "market" },
  sketchy: { id: "@someone/sketchy", name: "Clipboard sync", state: "running", kind: "third-party", source: "market", usage: usage() },
  translator: { id: "@someone/translator", name: "Translator", state: "running", kind: "third-party", source: "market", usage: usage() },
  linked: { id: "@me/linked", name: "Linked", state: "running", kind: "third-party", source: "manual", unreachableClients: ["island", "settings"], usage: usage() },
} satisfies Record<string, PluginStatus>;
export const NORMAL: PluginStatus[] = [PLUGIN.weather, PLUGIN.clock, PLUGIN.gadget, PLUGIN.local, PLUGIN.counter];
export const HOST: HostInfo = { pid: 4242, node: "22.15.0", startedAt: Date.now() - 65_000, safe: null, dev: false, rssBytes: 42 * MB, heapUsedBytes: 9 * MB, cpuMs: 830 };
export const held = (plugin: PluginStatus): PluginStatus => ({ ...plugin, state: plugin.state === "disabled" ? "disabled" : "safe-mode", blocked: { by: "safe-mode", mode: "third-party" } });

export const SKIPPED_NODES: HostNodeTried[] = [
  { path: "D:\\nodejs\\node.exe", reason: "shared" },
  { path: "C:\\Program Files\\nodejs\\node.exe", reason: "old", version: "20.11.0", minimum: "22.15.0" },
];
