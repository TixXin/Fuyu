import { Context, Service } from "@fuyu/plugin-base";
import { PACKAGES_DIR, dataDirOf, readBuiltins, readManifest, serviceError, startHost, type BuiltinCatalog, type Host, type PluginPackage, type PluginStatus, type ServiceEntry, type ServicesApi } from "@fuyu/plugin-base/host";

class Counter extends Service {
  value = 0;
  constructor(ctx: Context) {
    super(ctx, "counter");
  }
}

const host: Host = await startHost({ dir: "/tmp", watch: true, onLog: (entry) => entry.text });
const states: PluginStatus["state"][] = host.status().map((entry) => entry.state);
void Counter;
void states;

const offered: ServiceEntry[] = host.services();
const stopWatching: () => void = host.watchServices((list) => list.map((entry) => entry.name.length));
const detach: () => void = host.serviceHub.attachWindows({ connected: () => ["main"], publish: () => {} });
void host.serviceHub.windowCall("service.call", { service: "timers/v1", method: "list" }, "main");
// @ts-expect-error only the three service calls go to the hub
void host.serviceHub.windowCall("plugin.call", {}, "main");
const failed: string = serviceError("not-ready", "no provider").code;
const known: boolean = SERVICE_CALLS.includes("service.on");
declare const services: ServicesApi;
const echo = { name: "demo.echo/v1", methods: { echo: {} }, events: { said: {} } } as const;
const handle = services.provide(echo, { echo: (params, caller) => ({ params, window: caller.window ?? null }) });
const delivered: boolean = handle.emit("said", { at: 1 });
const reply: Promise<unknown> = services.get(echo).echo({ text: "hi" });
void services.get(echo).on("said", () => {});
void offered;
void stopWatching;
void detach;
void failed;
void known;
void delivered;
void reply;

import { connectHost, createServiceProxy, type HostConnection } from "@fuyu/plugin-base/client";
import { CLOSE, SERVICE_CALLS, SERVICE_TIMEOUT_MS, WINDOW_ORIGINS, type ServiceCallName } from "@fuyu/plugin-base/protocol";
import type { ServiceDefinitionLike } from "@fuyu/plugin-base";

const connection: HostConnection = connectHost<{ plugins: PluginStatus[] }>({
  resolve: async () => ({ port: 1, token: "t" }),
  window: "main",
  onSnapshot: (snapshot) => snapshot.plugins.length,
});
const code: 4401 = CLOSE.badToken;
void connection;
void code;
void WINDOW_ORIGINS;

const withBuiltins: Host = await startHost({ dir: "/tmp", builtins: "/app/builtins", dataDir: "/tmp/data" });
const builtinKinds: ("essential" | "builtin")[] = withBuiltins.builtins().map((entry) => entry.kind);
const catalog: BuiltinCatalog = readBuiltins("/app/builtins");
const folder: string = dataDirOf("/tmp/data", catalog.plugins[0]?.id ?? "timer");
void builtinKinds;
void folder;

const sourced: Host = await startHost({ dir: "/tmp", appVersion: "0.6.0" });
const sources: (string | undefined)[] = sourced.status().map((entry) => entry.source);
const undeclared: string[] | undefined = sourced.status()[0]?.undeclared?.provides;
const manifestErrors = sourced.status().flatMap((entry) => (entry.blocked?.by === "manifest" ? entry.blocked.errors.map((issue) => issue.code) : []));
const installed: PluginPackage = readManifest(`/tmp/${PACKAGES_DIR}/@ann/weather`, { allowExperimental: false, appVersion: "0.6.0" });
const windows: string[] = installed.clients.map((client) => client.window);
void sources;
void undeclared;
void manifestErrors;
void windows;

type EchoMethods = { echo(params: { text: string }): { text: string }; count(): { n: number } };
type EchoEvents = { said: { at: number } };
declare const typedEcho: ServiceDefinitionLike<EchoMethods, EchoEvents, {}>;
declare const pluginCtx: Context;
const typedHandle = pluginCtx.services.provide(typedEcho, { echo: ({ text }) => ({ text }), count: () => ({ n: 1 }) });
typedHandle.emit("said", { at: 1 });
// @ts-expect-error the payload of said is { at }
typedHandle.emit("said", { when: 1 });
// @ts-expect-error a provider must implement every declared method
pluginCtx.services.provide(typedEcho, { echo: ({ text }) => ({ text }) });
const typedReply: Promise<{ text: string }> = pluginCtx.services.get(typedEcho).echo({ text: "hi" });
const counted: Promise<{ n: number }> = pluginCtx.services.get(typedEcho).count();
// @ts-expect-error echo needs its text
void pluginCtx.services.get(typedEcho).echo({});
const version: Promise<{ version: string }> = pluginCtx.rust.call<{ version: string }>("app.version", null, { timeoutMs: 1000 });
void pluginCtx.rust.on("media", (data) => data);
const proxy = createServiceProxy((method, params, options) => connection.call(method, params, options));
const windowReply: Promise<{ text: string }> = proxy.get(typedEcho).echo({ text: "hi" });
void proxy.get(typedEcho).on("said", (data) => data.at.toFixed());
const callName: ServiceCallName = SERVICE_CALLS[0];
const defaultTimeout: 30000 = SERVICE_TIMEOUT_MS;
void [typedReply, counted, version, windowReply, callName, defaultTimeout];

import { commandsV1, defineService as defineFromBase, pluginConfigV1, pluginStorageV1, pluginWindowsV1 } from "@fuyu/plugin-base/services";
const pingV1 = defineFromBase<{ ping(): { ok: boolean } }>("demo.ping/v1", { methods: { ping: true } });
const pinged: Promise<{ ok: boolean }> = pluginCtx.services.get(pingV1).ping();
const dirPath: string = pluginCtx.dataDir;
const stopCommand: () => Promise<void> = pluginCtx.commands.register("open", () => ({ ok: true }));
const cfgNow = pluginCtx.config.get<{ limit: number }>();
const cfgNext: Promise<{ limit: number }> = pluginCtx.config.set<{ limit: number }>({ limit: 5 }, { clearKeys: ["oldLimit"] });
const cfgRaw = pluginCtx.config.readRaw();
const cfgCleared: Promise<{ limit: number }> = pluginCtx.config.clearKeys<{ limit: number }>(["oldLimit"]);
const stopCfg: () => Promise<void> = pluginCtx.config.onChange<{ limit: number }>((vals) => vals.limit.toFixed());
const storageVer: number = pluginCtx.storage.getSchemaVersion();
const nextStorageVer: Promise<number> = pluginCtx.storage.setSchemaVersion(2);
const storageReplaced = pluginCtx.services.get(pluginStorageV1).replace({ id: "@ann/weather", values: { a: 1 }, schemaVersion: 2, force: false });
const cfgRawSvc = pluginCtx.services.get(pluginConfigV1).readRaw?.({ id: "@ann/weather" });
const httpRes = pluginCtx.http.fetch("https://api.example.com");
const winCreated = pluginCtx.windows.create({ id: "hud", title: "HUD", alwaysOnTop: true });
const stopSlot = pluginCtx.slots.add("plugin-window.view/v1", { id: "hud", windowId: "hud", title: "HUD", component: () => null });
const cmdItems = pluginCtx.services.get(commandsV1).list();
const cfgEntry = pluginCtx.services.get(pluginConfigV1).get({ id: "@ann/weather" });
const winRules = pluginCtx.services.get(pluginWindowsV1).getRules({ id: "@ann/weather" });
void [pinged, dirPath, stopCommand, cfgNow, cfgNext, cfgRaw, cfgCleared, stopCfg, storageVer, nextStorageVer, storageReplaced, cfgRawSvc, httpRes, winCreated, stopSlot, cmdItems, cfgEntry, winRules];

import type { IslandWidgetSlotProps, SlotPropsMap } from "@fuyu/plugin-base";
const widgetView = (props: IslandWidgetSlotProps) => (props.width > props.height ? null : null);
const stopWidget = pluginCtx.slots.add("island.widget/v1", { id: "w", sizes: ["s", "m"], label: { "zh-CN": "组件", en: "Widget" }, component: widgetView });
// @ts-expect-error a widget lists its sizes
pluginCtx.slots.add("island.widget/v1", { id: "w", component: widgetView });
// @ts-expect-error an island page gets no width
pluginCtx.slots.add("island.page/v1", { id: "p", component: (props: { width: number }) => props.width });
const stopHeader = pluginCtx.slots.add("island.header/v1", { id: "h", component: ({ page }: { page: string }) => (page ? null : null) });
// @ts-expect-error an alert needs its popup
pluginCtx.slots.add("island.alert/v1", { id: "a", component: () => null });
const stopAlert = pluginCtx.slots.add("island.alert/v1", { id: "a", component: () => null, popup: () => null });
// @ts-expect-error a notice needs its buttons
pluginCtx.slots.add("island.notice/v1", { id: "n", component: () => null });
const stopDock = pluginCtx.slots.add("side-dock.action/v1", { id: "x", component: ({ size }: { size?: number }) => (size ? null : null), run: ({ edge }) => void edge });
const centerSize: SlotPropsMap["island.collapsed-center/v1"]["size"] = 24;
void [stopWidget, stopHeader, stopAlert, stopDock, centerSize];

import type { CommandView, CommandActionResult } from "@fuyu/plugin-base";
const bookmarks: CommandView = {
  type: "list",
  searchBar: { placeholder: { "zh-CN": "搜书签", en: "Search" }, filtering: "plugin", throttle: true },
  sections: [{ title: "最近", items: [{ id: "1", title: "Fuyu", icon: { image: "assets/star.png" }, accessories: [{ text: "3 天前", tone: "info" }], actions: [{ id: "copy", title: "复制", shortcut: "mod+c", copy: "https://example.com" }] }] }],
};
const stopView = pluginCtx.commands.view?.("bookmarks.search", async ({ query, signal }) => (signal.aborted || query ? bookmarks : { type: "detail", markdown: "# 空" }));
const stopAction = pluginCtx.commands.onAction?.("bookmarks.search", ({ item, values }) => (item ? { push: { command: "bookmarks.edit", args: { id: item.id } } } : { message: String(values.name ?? "") }));
const updated: Promise<boolean> | undefined = pluginCtx.commands.update?.("view-1", { appendMarkdown: "下一段" });
const navigation: CommandActionResult = { pop: 2, copy: "x", close: true };
// @ts-expect-error a form needs its submit button
const formView: CommandView = { type: "form", fields: [] };
// @ts-expect-error a grid cell needs its content
const gridView: CommandView = { type: "grid", sections: [{ items: [{ id: "a" }] }] };
const viewCall = pluginCtx.services.get(commandsV1).view({ plugin: "@ann/bookmarks", command: "bookmarks.search", query: "fu" });
void [stopView, stopAction, updated, navigation, formView, gridView, viewCall];

import type { KeyBindingEvent, PluginConfigSchema, PluginUpgradeHook, PluginUpgradeInfo } from "@fuyu/plugin-base";
const upgradeHook: PluginUpgradeHook = async (ctx, info: PluginUpgradeInfo) => {
  await ctx.config.set({ migratedFrom: info.fromVersion }, { clearKeys: info.ignoredKeys });
  await info.storage.setSchemaVersion(2);
};
void upgradeHook;
type BrowserKeyEvent = KeyBindingEvent & { readonly location: number; getModifierState(key: string): boolean };
const stopKey: () => Promise<void> = pluginCtx.keys.bind("Mod+K", (event: BrowserKeyEvent) => event.location > 0, { when: "focused", inInputs: true });
const reservedKeys: readonly string[] = pluginCtx.keys.reserved;
// @ts-expect-error keys only work while the plugin has focus
void pluginCtx.keys.bind("F2", () => {}, { when: "always" });
const formSchema: PluginConfigSchema = {
  type: "object",
  properties: {
    token: { type: "string", format: "secret" },
    tags: { type: "array", items: { type: "string", enum: ["a", "b"] }, enumTitles: { a: { "zh-CN": "甲", en: "A" } }, maxItems: 2 },
    proxy: { type: "object", properties: { host: { type: "string" }, port: { type: "integer" } }, when: { useProxy: true } },
  },
};
void [stopKey, reservedKeys, formSchema];

const { renderSlot } = await import("@fuyu/plugin-base/testing");
const rendered = await renderSlot((ctx: Context) => void ctx, { slot: "plugin-window.view/v1", props: { windowId: "hud" }, calls: { count: 1 } });
const button: HTMLButtonElement = rendered.getByText<HTMLButtonElement>("+1");
await rendered.click(button);
await rendered.input("input", "text");
const shown: string = rendered.text();
// @ts-expect-error
await renderSlot(() => {}, { slot: "island.nothing/v1" });
void [shown, rendered.calls[0]?.method];

import type { HostContext, WindowContext } from "@fuyu/plugin-base";
import type { HostContext as HostCtxFromHost } from "@fuyu/plugin-base/host";
import { HostCallError as UiHostCallError, Surface, usePluginLocale as uiUsePluginLocale, type WindowContext as WinCtxFromUi } from "@fuyu/plugin-base/client/ui";

declare const hostCtx: HostContext;
declare const hostCtx2: HostCtxFromHost;
declare const winCtx: WindowContext;
declare const winCtx2: WinCtxFromUi;

const hostDir: string = hostCtx.dataDir;
const hostOpen: Promise<void> = hostCtx2.island.open();
const stopSuspend: () => Promise<void> = hostCtx.lifecycle.onSuspend(({ reason, idleMinutes }) => (reason === "idle" ? { idleMinutes } : undefined));
const stopResume: () => Promise<void> = hostCtx.lifecycle.onResume<{ idleMinutes: number }>((saved, info) => void [saved.idleMinutes, info.suspendedAt, info.resumedAt]);
void [stopSuspend, stopResume];
const extHandle = hostCtx.extensions.define<{ title: string }, { text: string }, { ok: boolean }>("alice.sinks/v1", {
  allowHandoff: true,
  service: "alice.notes/v1",
  onChange: (entries) => entries.map((entry) => entry.data.title),
});
const extItems = extHandle.list();
const extResult: Promise<{ ok: boolean }> = extHandle.invoke("obsidian", { text: "hi" });
const extOff = hostCtx.extensions.contribute("alice.sinks/v1", { id: "obsidian", data: { title: "Obsidian" }, handler: () => ({ ok: true }) });
const extSummaries = hostCtx.extensions.list();
void [extItems, extResult, extOff, extSummaries];
// @ts-expect-error HostContext forbids window-only slots
void hostCtx.slots;
// @ts-expect-error HostContext forbids window-only keys
void hostCtx.keys;
// @ts-expect-error HostContext forbids window-only host bridge
void hostCtx.host;
// @ts-expect-error HostContext island has no collapse
void hostCtx.island.collapse;
// @ts-expect-error HostContext hides the kernel's fibers
void hostCtx.runtime;
// @ts-expect-error HostContext hides cordis accessors
void hostCtx.accessor;

const winCollapse: Promise<boolean> = winCtx.island.collapse();
const winHas: boolean = winCtx.services.has("timers/v1");
const winSlot = winCtx2.slots.add("island.collapsed/v1", {
  id: "chip",
  width: (ctx) => (ctx ? 80 : 60),
  shown: (ctx) => Boolean(ctx),
  component: () => null,
});
const centerSlot = winCtx.slots.add("island.collapsed-center/v1", {
  id: "center",
  width: ({ size }) => size,
  shown: ({ paused }) => !paused,
  component: () => null,
});
const noticeSlot = winCtx.slots.add("island.notice/v1", {
  id: "notice",
  actions: () => null,
  active: (sources) => Boolean(sources),
  component: () => null,
});
const catSlot = winCtx.slots.add("settings.category/v1", {
  id: "cat",
  available: (ctx) => Boolean(ctx),
  component: () => null,
});
const desktopSlot = winCtx.slots.add("desktop.widget/v1", {
  id: "desk",
  configSchema: formSchema,
  component: () => null,
});
const pageMetaSlot = winCtx.slots.add("island.page/v1", {
  id: "p2",
  enabled: true,
  fallback: false,
  fold: true,
  component: () => null,
});
const headerMetaSlot = winCtx.slots.add("island.header/v1", {
  id: "h2",
  enabled: ({ page }) => page === "p2",
  component: () => null,
});
const definedCustomSlot = winCtx.slots.define("alice.cards/v1", {
  surface: "plugin-window",
  kind: "list",
  perPlugin: 4,
  props: ["cardId"],
});
const dynamicCustomSlot = winCtx.slots.add("alice.cards/v1", {
  id: "custom-card",
  component: () => null,
});
// @ts-expect-error WindowContext forbids host-only dataDir
void winCtx.dataDir;
// @ts-expect-error WindowContext forbids host-only process
void winCtx.process;
// @ts-expect-error WindowContext forbids host-only storage
void winCtx.storage;
// @ts-expect-error WindowContext forbids host-only lifecycle
void winCtx.lifecycle;
// @ts-expect-error WindowContext forbids host-only extensions
void winCtx.extensions;
// @ts-expect-error WindowContext services cannot provide
void winCtx.services.provide;

const uiLocale: "zh-CN" | "en" = uiUsePluginLocale(winCtx);
const uiErr = new UiHostCallError("not-ready", "host away");
const uiErrCode: string = uiErr.code;
const surface = Surface({ variant: "glass", style: { "--fuyu-surface-radius": "18px", gap: 8 }, id: "today", ref: { current: null }, "data-fuyu-drag-handle": "", "aria-labelledby": "title", children: "text" });
// @ts-expect-error a preset that does not exist
Surface({ variant: "acrylic" });
// @ts-expect-error a variable the kit does not read
Surface({ style: { "--fuyu-surface-colour": "red" } });
// @ts-expect-error a number gets no unit in a CSS variable
Surface({ style: { "--fuyu-surface-radius": 18 } });
// @ts-expect-error a number gets no unit in a CSS variable
Surface({ style: { "--fuyu-surface-padding": 18 } });
// @ts-expect-error a clickable container needs a Button or ListRow inside
Surface({ onClick: () => undefined });
const enhanceActive: boolean | undefined = host.status()[0]?.enhances?.[0]?.active;
const requiredRange: string | undefined = host.status()[0]?.requires?.["@fuyu/base"];
void [hostDir, hostOpen, winCollapse, winHas, winSlot, centerSlot, noticeSlot, catSlot, desktopSlot, pageMetaSlot, headerMetaSlot, definedCustomSlot, dynamicCustomSlot, uiLocale, uiErrCode, surface, enhanceActive, requiredRange];
