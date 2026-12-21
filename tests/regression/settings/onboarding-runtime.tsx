import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { marketV1, type MarketCatalogSnapshot } from "@fuyu/plugin-services";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import catalog from "../../../src/desktop/ui/features/builtins.json";
import { BUILTIN_PLUGINS_CHANGED, type BuiltinPlugin, type HostConnection } from "../../../src/desktop/ui/features/plugin-kernel/api";
import { resetIslandHostState } from "../../../src/desktop/ui/features/plugin-kernel/islandHostState";
import { windowServices } from "../../../src/desktop/ui/features/plugin-kernel/services";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import { IslandApp } from "../../../src/desktop/ui/windows/island/IslandApp";
import { OnboardingWindow } from "../../../src/desktop/ui/windows/onboarding/OnboardingWindow";
import { until } from "../shared/pollUntil";
import { stubCommunityFetch } from "./onboardingFetch";
import { mockInspectOfflinePackages, mockInstallOfflinePackages } from "./onboardingRuntimeMocks";

const query = new URLSearchParams(location.search);
const automated = query.has("test");
Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: automated });

stubCommunityFetch();

const loc = (zh: string, en: string) => ({ "zh-CN": zh, en });
const allOffBuiltins: BuiltinPlugin[] = catalog.plugins.map(({ id, kind }) => ({
  id,
  kind: kind === "essential" ? "essential" : "builtin",
  enabled: kind === "essential",
  background: [],
  config: {},
}));

let hostConnection: HostConnection = {
  enabled: true,
  port: null,
  token: null,
  generation: null,
  node: { state: "downloading", downloaded: 12 * 1024 * 1024, total: 40 * 1024 * 1024, source: "cdn.npmmirror.com" },
};
const marketState = { manualAllowed: false, manualToggleCalls: 0, installCalls: 0, offlinePickMode: "mixed" as "mixed" | "official" };
let firstFailLeft = true;
const installedIds = new Set<string>();
const commands: { command: string; args: Record<string, unknown> }[] = [];

function buildCatalog(): MarketCatalogSnapshot {
  const mkPlugin = (name: string, zh: string, en: string) => ({
    name,
    official: true,
    publisher: { github: "TixXin", official: true },
    displayName: loc(zh, en),
    description: loc(`${zh}描述`, `${en} description`),
    categories: ["productivity"],
    installedVersion: installedIds.has(name) ? "1.0.0" : null,
    enabled: installedIds.has(name),
    source: installedIds.has(name) ? ("market" as const) : null,
    revoked: false,
    install: null,
    manual: null,
    autoUpdate: null,
  });
  return {
    plugins: [
      mkPlugin("@fuyu/github-issues", "GitHub Issues", "GitHub Issues"),
      mkPlugin("@fuyu/system-monitor", "系统监控", "System monitor"),
    ],
    bundles: [
      {
        id: "persona-developer",
        displayName: loc("开发者", "Developer"),
        description: loc("写代码常用插件", "Developer tools"),
        onboarding: true,
        members: [
          { name: "@fuyu/github-issues", state: installedIds.has("@fuyu/github-issues") ? "installed" : "available" },
          { name: "@fuyu/system-monitor", state: installedIds.has("@fuyu/system-monitor") ? "installed" : "available" },
        ],
      },
    ],
    installed: [...installedIds].map((id) => ({ id, version: "1.0.0", source: "market" as const, enabled: true })),
    updatedAt: 1,
    manualAllowed: marketState.manualAllowed,
    error: null,
  };
}

mockIPC((command, payload) => {
  const args = (payload ?? {}) as Record<string, unknown>;
  commands.push({ command, args });
  switch (command) {
    case "get_plugin_host_connection": return hostConnection;
    case "retry_plugin_host_node":
      hostConnection = { ...hostConnection, node: { state: "checking" } };
      return true;
    case "get_plugin_host_node_archive":
      return { version: "26.13.1", fileName: "node-v26.13.1.tar.xz", extension: "tar.xz", sha256: "abc123", urls: ["https://cdn.npmmirror.com/node.tar.xz"] };
    case "get_builtin_plugins": return allOffBuiltins.map((item) => ({ ...item, config: { ...item.config } }));
    case "set_builtin_plugin_enabled":
      void emit(BUILTIN_PLUGINS_CHANGED, allOffBuiltins);
      return allOffBuiltins;
    case "get_island_edge": return "top";
    case "get_island_top_tuck_clipped": return false;
    case "get_island_bottom_tuck_clipped": return false;
    case "get_island_taskbar": return { docked: false, placed: false, light: false };
    case "get_taskbar_layout": return [{ edge: "bottom" }];
    case "get_foreground_fullscreen": return { active: false, onIslandMonitor: false };
    case "get_foreground_app": return null;
    case "get_active_pointer_watchers": return [];
    case "get_v2_plugin_migration": return { v2Count: 0, installed: [], missing: [], manual: [], dismissedBanner: true, dismissedPage: true };
    case "get_clipboard_history": return { settings: { enabled: false, winV: false, shortcut: "Ctrl+Shift+W", shortcutEnabled: false }, items: [] };
    case "get_launch_at_startup": return false;
    case "get_file_shelf": return { items: [] };
    case "get_custom_panels": return null;
    case "set_island_interaction": return "disabled";
    case "show_ready_island": return null;
    case "plugin:app|version": return "0.3.19";
    case "plugin:dialog|open":
      return marketState.offlinePickMode === "official"
        ? ["/tmp/fuyu-stock-1.6.2.fuyu"]
        : ["/tmp/e125-a.fuyu", "/tmp/e125-b.fuyu", "/tmp/e125-c.fuyu", "/tmp/e125-needs-dep.fuyu"];
    case "read_plugin_package_files": {
      const paths = Array.isArray(args.paths) ? args.paths : [];
      return paths.map((path) => {
        const text = String(path);
        const fileName = text.split(/[\\/]/).pop() ?? "pkg.fuyu";
        return { path: text, fileName, base64: "AAAA" };
      });
    }
    default: return null;
  }
}, { shouldMockEvents: true });
mockWindows("onboarding");

const original = new Map(Object.entries(localStorage).filter(([key]) => key.startsWith("fuyu-")));
const restore = () => {
  for (const key of Object.keys(localStorage).filter((key) => key.startsWith("fuyu-"))) {
    if (!original.has(key)) localStorage.removeItem(key);
  }
  for (const [key, value] of original) localStorage.setItem(key, value);
};
window.addEventListener("beforeunload", restore);

localStorage.setItem(LOCALE_STORAGE_KEY, query.get("locale") === "en" ? "en" : "zh-CN");
const clearKeys = () => {
  for (const key of [
    "fuyu-settings",
    "fuyu-onboarding-welcome",
    "fuyu-onboarding-demo",
    "fuyu-onboarding-bundle",
    "fuyu-onboarding-director",
    "fuyu-onboarding-mode",
    "fuyu-onboarding-guide-version",
    "fuyu-custom-panels",
  ]) {
    localStorage.removeItem(key);
  }
};
clearKeys();

const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const wait = (ms: number) => act(async () => { await new Promise((resolve) => setTimeout(resolve, ms)); });
const button = (label: string) => [...document.querySelectorAll<HTMLButtonElement>("button")].find((found) => found.textContent?.trim() === label);
const press = async (label: string) => {
  const target = button(label);
  if (!target) throw new Error(`Missing button ${label}`);
  await act(async () => { target.click(); });
  await wait(15);
};

const rootEl = document.getElementById("root")!;
let root = createRoot(rootEl);

const mountMarketService = () => {
  const methodNames = marketV1.methods instanceof Set ? [...marketV1.methods] : Object.keys(marketV1.methods);
  const stubs = Object.fromEntries(methodNames.map((method) => [method, () => null]));
  const handle = windowServices.provide(marketV1, {
    ...stubs,
    catalog: () => buildCatalog(),
    refresh: () => buildCatalog(),
    setManualAllowed: ({ allowed }: { allowed: boolean }) => {
      marketState.manualToggleCalls += 1;
      marketState.manualAllowed = allowed;
      return { manualAllowed: marketState.manualAllowed };
    },
    installMarket: async ({ name }: { name: string }) => {
      marketState.installCalls += 1;
      if (name === "@fuyu/github-issues" && firstFailLeft) {
        firstFailLeft = false;
        throw new Error("mirror timeout");
      }
      installedIds.add(name);
      return {
        id: name,
        version: "1.0.0",
        source: "market" as const,
        sha256: "deadbeef",
        confirmation: { unreviewed: false, official: true, network: [], nodeApis: [], provides: [], replaces: [], slots: [] },
      };
    },
    inspectPackages: ({ files }: { files: { fileName?: string }[] }) => mockInspectOfflinePackages(files),
    installFiles: () => mockInstallOfflinePackages(),
  } as unknown as Parameters<typeof windowServices.provide<typeof marketV1>>[1], { owner: "updater" });
  return () => handle.dispose();
};

const closed = { x: innerWidth / 2 - 130, y: 0, width: 260, height: 38, expanded: false };
let disposeMarket: (() => void) | null = null;
window.addEventListener("beforeunload", () => disposeMarket?.());

if (!automated) {
  mountMarketService();
  root.render(<StrictMode><I18nProvider><OnboardingWindow /></I18nProvider></StrictMode>);
  setTimeout(() => void emit("onboarding-island", closed), 200);
} else {
  try {
    await act(async () => { root.render(<StrictMode><I18nProvider><IslandApp /></I18nProvider></StrictMode>); });
    await until(() => Boolean(document.querySelector("[data-empty-island-greeting]")));
    check(Boolean(document.querySelector("[data-empty-island-greeting]")), "First-run empty island shows greeting without waiting for Node");
    await act(async () => { document.querySelector<HTMLButtonElement>(".island__open-button")!.click(); });
    await until(() => Boolean(document.querySelector("[data-empty-island]")));
    check(Boolean(document.querySelector('[data-action="empty-island-open-guide"]')) && Boolean(document.querySelector('[data-action="empty-island-open-market"]')), "Expanded empty island renders starter guide and market buttons without Node");
    const emptyEl = document.querySelector<HTMLElement>("[data-empty-island]")!;
    check(emptyEl.scrollWidth <= emptyEl.clientWidth, "Empty island panel fits without horizontal overflow");

    await act(async () => { root.unmount(); });
    resetIslandHostState();
    localStorage.setItem("fuyu-settings", JSON.stringify({ themeMode: "dark" }));
    localStorage.setItem("fuyu-custom-panels", JSON.stringify({ version: 1, panels: [{ id: "fuyu", name: "", icon: "layout-grid", mode: "grid", items: [{ widget: "@fuyu/weather:card", size: "m", x: 0, y: 0, w: 31, h: 15 }] }] }));
    hostConnection = { enabled: true, port: null, token: null, generation: null, node: { state: "failed", error: "host offline", cause: "network" } };
    root = createRoot(rootEl);
    await act(async () => { root.render(<StrictMode><I18nProvider><IslandApp /></I18nProvider></StrictMode>); });
    await act(async () => { document.querySelector<HTMLButtonElement>(".island__open-button")!.click(); });
    await until(() => Boolean(document.querySelector("[data-island-host-error-banner]")));
    check(!document.querySelector("[data-empty-island]") && Boolean(document.querySelector('[data-widget="@fuyu/weather:card"]')), "Saved panel items stay intact and show host error banner instead of empty-island guide when host fails");

    await act(async () => { root.unmount(); });
    resetIslandHostState();
    localStorage.removeItem("fuyu-custom-panels");
    root = createRoot(rootEl);
    await act(async () => { root.render(<StrictMode><I18nProvider><IslandApp /></I18nProvider></StrictMode>); });
    await act(async () => { document.querySelector<HTMLButtonElement>(".island__open-button")!.click(); });
    await until(() => Boolean(document.querySelector("[data-island-host-error]")));
    check(!document.querySelector("[data-empty-island]") && Boolean(document.querySelector('[data-action="island-host-error-retry"]')), "Disconnected host without saved panel shows host error state instead of empty-island guide");

    await act(async () => { root.unmount(); });
    resetIslandHostState();
    clearKeys();
    hostConnection = { enabled: true, port: null, token: null, generation: null, node: { state: "downloading", downloaded: 12 * 1024 * 1024, total: 40 * 1024 * 1024, source: "cdn.npmmirror.com" } };
    root = createRoot(rootEl);
    await act(async () => { root.render(<StrictMode><I18nProvider><OnboardingWindow /></I18nProvider></StrictMode>); });
    await act(async () => { await emit("onboarding-island", closed); });
    await until(() => Boolean(document.querySelector('[data-onboarding-runtime="downloading"]')));
    await until(() => Boolean(button("开始定制浮屿")));
    check(document.querySelector("[data-node-mirror]")?.getAttribute("data-node-mirror") === "cdn.npmmirror.com", "Onboarding displays parallel Node download progress and mirror host");

    await press("开始定制浮屿");
    await press("下一步");
    await act(async () => { document.querySelector<HTMLButtonElement>(".outfit-act__persona:nth-child(1)")!.click(); });
    await wait(20);
    await until(() => Boolean(document.querySelector('[data-action="outfit-install-persona-bundles"]')));
    await act(async () => { document.querySelector<HTMLButtonElement>('[data-action="outfit-install-persona-bundles"]')!.click(); });
    await until(() => Boolean(document.querySelector("[data-installer-queued]")));
    check(Boolean(document.querySelector("[data-installer-queued]")), "Picking a role while Node is downloading queues the market bundle instead of failing");

    await act(async () => { document.querySelector<HTMLButtonElement>(".onboarding__close")!.click(); });
    await until(() => Boolean(document.querySelector("[data-onboarding-close-confirm]")));
    check(Boolean(document.querySelector("[data-onboarding-close-confirm]")), "Closing onboarding while plugins are queued asks for confirmation first");
    await act(async () => { document.querySelector<HTMLButtonElement>('[data-action="onboarding-confirm-stay"]')!.click(); });
    await until(() => !document.querySelector("[data-onboarding-close-confirm]"));

    hostConnection = { enabled: true, port: 43123, token: "tok", generation: 1, node: { state: "ready" } };
    await until(() => Boolean(document.querySelector('[data-onboarding-runtime="queue"]')), 4000);
    check(marketState.installCalls === 0 && Boolean(document.querySelector("[data-installer-queued]")), "Auto-resume waits for window-to-host service readiness after host port is up instead of failing the batch");

    disposeMarket = mountMarketService();
    await until(() => document.querySelector('[data-install-plugin="@fuyu/system-monitor"]')?.getAttribute("data-install-status") === "installed", 4000);
    check(document.querySelector('[data-install-plugin="@fuyu/github-issues"]')?.getAttribute("data-install-status") === "failed", "A single plugin failure is surfaced without blocking the rest of the bundle");
    check(document.querySelector('[data-install-plugin="@fuyu/system-monitor"]')?.getAttribute("data-install-status") === "installed", "Remaining plugins still install when one plugin fails");

    await act(async () => { document.querySelector<HTMLButtonElement>('[data-retry-plugin="@fuyu/github-issues"]')!.click(); });
    await until(() => Boolean(document.querySelector("[data-installer-done]")), 4000);
    check(document.querySelector('[data-install-plugin="@fuyu/github-issues"]')?.getAttribute("data-install-status") === "installed", "Retrying the failed plugin finishes installation in-place inside onboarding");

    await act(async () => { root.unmount(); });
    hostConnection = { enabled: true, port: null, token: null, generation: null, node: { state: "failed", error: "offline", cause: "network" } };
    root = createRoot(rootEl);
    await act(async () => { root.render(<StrictMode><I18nProvider><OnboardingWindow /></I18nProvider></StrictMode>); });
    await act(async () => { await emit("onboarding-island", closed); });
    await until(() => Boolean(document.querySelector('[data-onboarding-runtime="failed"]')), 4000);
    await act(async () => { document.querySelector<HTMLButtonElement>('[data-action="onboarding-node-offline"]')!.click(); });
    await until(() => Boolean(document.querySelector('[data-offline-exit="node"]')));
    check(Boolean(document.querySelector('[data-offline-exit="node"]')) && Boolean(document.querySelector('[data-offline-exit="fuyu"]')) && Boolean(document.querySelector('[data-offline-exit="empty-island"]')), "Offline state exposes all three exits: Node import, .fuyu import, and start with empty island");
    check(Boolean(document.querySelector("[data-fuyu-needs-node]")), "Offline .fuyu import explains Node runtime is required first while host is disconnected");

    await act(async () => { document.querySelector<HTMLButtonElement>('[data-action="onboarding-node-retry"]')!.click(); });
    hostConnection = { enabled: true, port: 43123, token: "tok", generation: 2, node: { state: "ready" } };
    await until(() => Boolean(document.querySelector('[data-action="onboarding-manual-toggle"]')), 4000);
    check(marketState.manualToggleCalls === 0 && (document.querySelector<HTMLButtonElement>('[data-action="onboarding-pick-fuyu"]')?.disabled === true), "Offline .fuyu import never silently enables manualAllowed; pick button stays disabled until user toggles it");
    await act(async () => { document.querySelector<HTMLInputElement>('[data-action="onboarding-manual-toggle"]')!.click(); });
    await until(() => document.querySelector<HTMLButtonElement>('[data-action="onboarding-pick-fuyu"]')?.disabled === false);
    check(marketState.manualToggleCalls === 1 && marketState.manualAllowed === true, "Explicitly toggling manual install enables .fuyu package selection");

    marketState.offlinePickMode = "mixed";
    await act(async () => { document.querySelector<HTMLButtonElement>('[data-action="onboarding-pick-fuyu"]')!.click(); });
    await until(() => Boolean(document.querySelector('[data-action="onboarding-confirm-fuyu"]')));
    const confirmBtnText = document.querySelector<HTMLButtonElement>('[data-action="onboarding-confirm-fuyu"]')?.textContent?.trim() ?? "";
    const skippedBoxText = document.querySelector<HTMLElement>("[data-onboarding-fuyu-skipped]")?.textContent ?? "";
    check(confirmBtnText === "确认安装 3 个插件包", `Batch confirm button counts only installable packages (got: ${confirmBtnText})`);
    check(skippedBoxText.includes("@winreal/e125-needs-dep") && skippedBoxText.includes("@winreal/e125-missing"), "Skipped batch section separately lists missing-dependency package and reason");

    await act(async () => { document.querySelector<HTMLButtonElement>('[data-action="onboarding-confirm-fuyu"]')!.click(); });
    await until(() => Boolean(document.querySelector("[data-onboarding-fuyu-done]")));
    const doneText = document.querySelector<HTMLElement>("[data-onboarding-fuyu-done]")?.textContent ?? "";
    const failedListText = document.querySelector<HTMLElement>("[data-onboarding-fuyu-failed-list]")?.textContent ?? "";
    check(doneText.includes("3") && doneText.includes("@winreal/e125-needs-dep"), `Install result summary names uninstalled package (got: ${doneText})`);
    check(failedListText.includes("@winreal/e125-needs-dep") && failedListText.includes("@winreal/e125-missing"), "Install result failed list shows uninstalled package and missing dependency");

    marketState.offlinePickMode = "official";
    await act(async () => { document.querySelector<HTMLButtonElement>('[data-action="onboarding-pick-fuyu"]')!.click(); });
    await until(() => Boolean(document.querySelector("[data-onboarding-official-offline-exit]")));
    const officialSkippedText = document.querySelector<HTMLElement>("[data-onboarding-fuyu-skipped]")?.textContent ?? "";
    check(!document.querySelector('[data-action="onboarding-confirm-fuyu"]'), "Confirm button stays hidden when only blocked official packages are selected");
    check(
      officialSkippedText.includes("这台电脑还没联网验证过官方插件签名，联网一次后即可安装；也可以先以空岛开始"),
      "Blocked official package without cached index explains why and how to proceed",
    );
    check(
      Boolean(document.querySelector('[data-action="onboarding-official-exit-empty-island"]'))
        && Boolean(document.querySelector('[data-action="onboarding-official-exit-refresh"]')),
      "Offline official package block offers direct empty-island and online-verify exits",
    );

    const card = document.querySelector<HTMLElement>(".onboarding__body")!;
    check(card.scrollWidth <= card.clientWidth, "Offline onboarding view fits cleanly without horizontal overflow");
    await act(async () => { document.querySelector<HTMLButtonElement>('[data-action="onboarding-start-empty-island"]')!.click(); });
    await wait(20);
    const welcome = JSON.parse(localStorage.getItem("fuyu-onboarding-welcome") ?? "{}") as { kind?: string };
    check(welcome.kind === "ready", "Start with empty island exits onboarding cleanly and sends ready greeting");

    document.documentElement.dataset.testResult = "passed";
  } catch (error) {
    document.documentElement.dataset.testResult = "failed";
    messages.push(`FAIL ${String(error)}`);
    console.error(error);
  } finally {
    restore();
    document.getElementById("results")!.textContent = messages.join("\n");
  }
}
