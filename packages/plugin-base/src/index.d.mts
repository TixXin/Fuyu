import type { ComponentType, ReactNode } from "react";
import type { Context as CordisContext } from "cordis";
import type { RustApi } from "./host/index.mjs";
import type { LocaleId, LocalizedText, SlotName } from "./protocol.mjs";
import type { Json, PluginWindowState, ServiceClient, ServiceDefinitionLike, ServiceEntry, ServicesApi } from "./services.mjs";
import type { AppContext } from "./app/context.mjs";
import type {
  DefinedSlotHandle,
  DefinedSlotRenderOptions,
  DynamicSlotItemInput,
  PublicSlotContribution,
  SlotAcceptMode,
  SlotBoundaryFailure,
  SlotItemFor,
  SlotPropsMap,
  SlotRule,
} from "./slot-props.mjs";
import type { CommandActionEvent, CommandActionResult, CommandView, CommandViewPatch, CommandViewRequest } from "./command-views.mjs";

export { Context, Service } from "cordis";
export type * from "./services.mjs";
export type { DefinedSlotHandle, DefinedSlotRenderOptions, PublicSlotContribution, SlotAcceptMode, SlotBoundaryFailure, SlotRule };
export type { PluginEnhancementStatus, PluginRequirementMissing, RustApi, RustCallOptions } from "./host/index.mjs";
export type { LocaleId, LocalizedText } from "./protocol.mjs";
export type * from "./app/context.mjs";
export type * from "./slot-props.mjs";

export interface PluginLocaleApi {
  /**
   * The app's current interface language (`"zh-CN"` or `"en"`). Matches the language chosen in the app's settings,
   * both in host code (even before any window connects) and in every window.
   */
  readonly current: LocaleId;
  /**
   * Subscribes to interface language changes. Returns an unsubscribe function and automatically cleans up when
   * this plugin stops.
   */
  onChange(listener: (locale: LocaleId) => void): () => Promise<void>;
  /**
   * Picks the text matching the current interface language from a map such as `{ "zh-CN": "…", en: "…" }`,
   * falling back to the other language when one is missing. Strings are returned trimmed as-is.
   */
  pick(map: LocalizedText | null | undefined): string;
}

/**
 * Window stacking layer:
 * - `"normal"` (default): regular window that follows system behavior and minimizes on Win+D / Win+M.
 * - `"desktop"`: stays on the desktop above wallpaper and below regular windows, and reattaches across Win+D / Win+M / desktop host shifts on Windows. Visible by default even for users who have never used Desktop Widgets; hidden only when the user explicitly turns off Desktop Widgets in Settings → General → What shows on the desktop → Desktop Widgets (or disables the built-in Desktop Widgets feature), in which case `create()` / `list()` report `visible: true` with `suppressed: true`.
 */
export type PluginWindowLayer = "normal" | "desktop";

export interface PluginWindowSpec {
  id: string;
  title?: string;
  kind?: string;
  /** `"normal"` (default, minimizes on Win+D) or `"desktop"` (pinned to desktop; hidden only when the user turns off Desktop Widgets in Settings → General → What shows on the desktop → Desktop Widgets, reporting `suppressed: true`). */
  layer?: PluginWindowLayer;
  /** Logical window width (48–4096). Remembered by the host across Windows mixed-DPI transitions; scaled to physical pixels using the window's actual OS DPI. */
  width?: number;
  /** Logical window height (48–4096). Remembered by the host across Windows mixed-DPI transitions; scaled to physical pixels using the window's actual OS DPI. */
  height?: number;
  /**
   * Logical X coordinate in Fuyu's unified display space. Matches `physical / scaleFactor` on single displays,
   * uniform-scale multi-monitor setups, and macOS (points). On Windows mixed-DPI setups, displays are stitched
   * without overlap along shared physical edges from the primary display (continuous across shared full edges;
   * coordinates in non-aligned gaps clamp to the nearest display's physical bounds). Prefer `displayId` / `anchor`
   * over dividing `system-control/v1` `displays()` physical origins by `scaleFactor`.
   */
  x?: number | null;
  /**
   * Logical Y coordinate in Fuyu's unified display space. See `x` for mixed-DPI multi-monitor mapping and
   * legacy coordinate compatibility.
   */
  y?: number | null;
  alwaysOnTop?: boolean;
  clickThrough?: boolean;
  resizable?: boolean;
  visible?: boolean;
}

export interface PluginWindowPatch {
  title?: string;
  layer?: PluginWindowLayer;
  /** New logical width; omitting it keeps the host's stored logical width intact even across mixed-DPI boundaries. */
  width?: number;
  /** New logical height; omitting it keeps the host's stored logical height intact even across mixed-DPI boundaries. */
  height?: number;
  /** New logical X coordinate in Fuyu's unified display space (see `PluginWindowSpec.x`). */
  x?: number | null;
  /** New logical Y coordinate in Fuyu's unified display space (see `PluginWindowSpec.y`). */
  y?: number | null;
  alwaysOnTop?: boolean;
  clickThrough?: boolean;
  resizable?: boolean;
  visible?: boolean;
}

export interface PluginWindowEvent {
  windowId: string;
  /**
   * `"focused"`, `"moved"`, `"resized"`, `"closed"`, `"suppressed"`, `"restored"`, or `"pointer"`: on macOS, the pointer
   * entered (`inside: true`) or left the window, with or without focus. Ignore types you do not know.
   */
  type: string;
  [key: string]: unknown;
}

export type HttpInput = string | { readonly href: string } | { readonly url: string };

export interface HttpResponseLike {
  readonly ok: boolean;
  readonly status: number;
  readonly statusText: string;
  readonly url: string;
  readonly headers: unknown;
  text(): Promise<string>;
  json(): Promise<any>;
  arrayBuffer(): Promise<ArrayBuffer>;
  [key: string]: any;
}

export type HttpFetch = (input: any, init?: Record<string, any>) => Promise<HttpResponseLike>;

export type SearchSourceIcon =
  | "app-window" | "file" | "folder" | "terminal" | "calculator" | "clipboard" | "list-todo" | "notebook"
  | "globe" | "search" | "zap" | "star" | "settings" | "music" | "calendar" | "wand"
  | `emoji:${string}` | `text:${string}`;

export interface SearchSourceItem {
  id: string;
  title: string;
  subtitle?: string;
  icon?: SearchSourceIcon;
  keywords?: string[];
  keyword?: string;
  score?: number;
  dedupe?: string;
  copy?: string;
  [field: string]: unknown;
}

export interface SearchSourceRunResult {
  message?: string;
  keepOpen?: boolean;
  /** A built-in island page, or (from Fuyu 0.3.17-beta.6) one this plugin registered in `island.page/v1`. */
  page?: string;
  copy?: string;
}

export interface SearchSourceSpec<Item extends SearchSourceItem = SearchSourceItem> {
  id: string;
  label: { "zh-CN": string; en: string };
  icon?: SearchSourceIcon;
  keyword?: string;
  order?: number;
  items?(context: { locale: "zh-CN" | "en" }): Item[] | Promise<Item[]>;
  /** `id` is set only when a pinned item is opened after Fuyu forgot it: `text` is its title, which may be shorter than `minLength`, and an answer that holds the item with this `id` lets it run. */
  search?(query: { text: string; locale: "zh-CN" | "en"; id?: string }, options: { signal: { readonly aborted: boolean; addEventListener(type: "abort", listener: () => void): void }; limit: number }): Item[] | Promise<Item[]>;
  minLength?: number;
  timeoutMs?: number;
  cacheMs?: number;
  run?(item: Item, context: { locale: "zh-CN" | "en"; text: string }): SearchSourceRunResult | void | Promise<SearchSourceRunResult | void>;
}

export interface SearchSourcesApi {
  register<Item extends SearchSourceItem>(spec: SearchSourceSpec<Item>): () => void;
  changed(id: string): boolean;
}

export interface KeyBindingOptions {
  /** Only `"focused"` for now: the key works while focus, or the last click, is inside this plugin's own slot, layer (FuyuPortal) or window. */
  when?: "focused";
  /** Also fire while a text field, text area or contenteditable inside the slot has focus. Default false. */
  inInputs?: boolean;
}

/** The browser's KeyboardEvent, as much of it as the island promises; a handler typed with `KeyboardEvent` fits too. */
export interface KeyBindingEvent {
  readonly key: string;
  readonly code: string;
  readonly ctrlKey: boolean;
  readonly altKey: boolean;
  readonly shiftKey: boolean;
  readonly metaKey: boolean;
  readonly repeat: boolean;
  preventDefault(): void;
  stopPropagation(): void;
}

export type KeyBindingHandler = { bivarianceHack(event: KeyBindingEvent): boolean | void }["bivarianceHack"];

export interface PluginStorageChange {
  values: Record<string, Json>;
  /** `"plugin"` when this plugin wrote it, `"sync"` when it came from another device. */
  origin: "plugin" | "sync";
}

export interface PluginConfigRawData {
  /** Unfiltered raw contents of `config.json`, including legacy keys not declared in the current schema. */
  raw: Record<string, Json>;
  /** Keys currently ignored by the active `fuyu.config` schema. */
  ignoredKeys: string[];
}

export interface PluginConfigSetOptions {
  /** Keys to explicitly delete from `config.json` (for example after migrating legacy keys). */
  clearKeys?: string[];
}

export interface PluginUpgradeInfo {
  /** Previously recorded `lastRunVersion` of this plugin before the upgrade. */
  fromVersion: string;
  /** Current `package.json` version of this plugin. */
  toVersion: string;
  /** Unfiltered raw contents of `config.json` prior to `apply`. */
  rawConfig: Record<string, Json>;
  /** Keys in `rawConfig` ignored by the current `fuyu.config` schema. */
  ignoredKeys: string[];
  /** Shortcut to this plugin's `ctx.storage` API. */
  storage: PluginStorageApi;
}

export interface PluginSuspendContext {
  /** Why the host is unloading this plugin's host fiber. */
  readonly reason: "idle";
  /** Configured `fuyu.idleUnload` threshold in minutes. */
  readonly idleMinutes: number;
  /** Epoch timestamp (milliseconds) when the suspend started. */
  readonly at: number;
}

export interface PluginResumeInfo<State extends Json = Json> {
  /** Deserialized snapshot returned by `onSuspend` before the last idle unload. */
  readonly state: State;
  /** Epoch timestamp (milliseconds) when the plugin was suspended. */
  readonly suspendedAt: number;
  /** Epoch timestamp (milliseconds) when the plugin resumed. */
  readonly resumedAt: number;
  /** Why the plugin was previously suspended. */
  readonly reason: "idle";
}

export interface PluginLifecycleApi {
  /**
   * Registers a snapshot producer called just before `IdleUnload` disposes this plugin's host fiber.
   * Return a JSON-serializable value (up to 64 KB serialized UTF-8) or `undefined` to skip saving a snapshot.
   * Must finish within the host suspend timeout (default 2000 ms); throwing, returning invalid or oversized data,
   * or timing out is logged and ignored so unloading is never blocked.
   * Automatically unregistered when this plugin stops. From Fuyu 0.3.18-beta.1: on an older one
   * even reading `ctx.lifecycle` throws, so set `engines.fuyu` to `>=0.3.18-beta.1`.
   */
  onSuspend<State extends Json = Json>(
    handler: (context: PluginSuspendContext) => State | undefined | void | Promise<State | undefined | void>,
  ): () => Promise<void>;
  /**
   * Registers a handler invoked with the previously saved snapshot when this plugin wakes up again after an idle
   * unload. When a snapshot is already waiting during `apply(ctx)`, the handler runs immediately (and async handlers
   * are awaited before activation settles, bounded by the suspend timeout); errors or timeouts are logged without
   * blocking startup. Automatically unregistered when this plugin stops.
   */
  onResume<State extends Json = Json>(
    handler: (state: State, info: PluginResumeInfo<State>) => void | Promise<void>,
  ): () => Promise<void>;
}

/**
 * Optional lifecycle hook exported by a plugin host module (`export async function onUpgrade(ctx, info)` or
 * `export default { onUpgrade(ctx, info) { ... }, apply(ctx) { ... } }`). Invoked once before `apply(ctx)` when
 * a previously installed plugin starts under a different version; not called on fresh install or same-version restarts.
 */
export type PluginUpgradeHook = (ctx: HostContext, info: PluginUpgradeInfo) => void | Promise<void>;

export interface PluginStorageApi {
  get<T extends Json = Json>(key: string): T | undefined;
  keys(): string[];
  all(): Record<string, Json>;
  /** Stores `value` under `key`; `undefined` deletes it. */
  set(key: string, value: Json | undefined): Promise<void>;
  /** Whether there was a value to delete. */
  delete(key: string): Promise<boolean>;
  clear(): Promise<void>;
  /** Returns the current storage schema version (defaults to `0`). */
  getSchemaVersion(): number;
  /** Persists a non-negative integer schema version so older devices cannot overwrite newer synced storage. */
  setSchemaVersion(version: number): Promise<number>;
  onChange(listener: (change: PluginStorageChange) => void): () => Promise<void>;
}

export interface KeysApi {
  /**
   * From Fuyu 0.3.17-beta.6, window code only. `combo` is keys joined by `+`, such as `"Mod+K"`, `"Shift+Enter"`,
   * `"Alt+ArrowUp"` or `"F2"`; `Mod` is ⌘ on macOS and Ctrl elsewhere. Throws a `KeyBindingError` with code
   * `reserved` for a key the island keeps (see `reserved`) and `bad-combo` for one it cannot read. The handler gets the
   * KeyboardEvent; the host calls preventDefault and stops it, unless the handler returns `false`. Unbinds when this
   * plugin stops. Check `typeof ctx.keys?.bind === "function"` to support older Fuyu.
   */
  bind(combo: string, handler: KeyBindingHandler, options?: KeyBindingOptions): () => Promise<void>;
  /** The combos `bind` refuses: Escape, Tab, Shift+Tab, Mod+Comma, Ctrl+Tab, Ctrl+Shift+Tab, Alt+1 … Alt+9. */
  readonly reserved: readonly string[];
}

export interface HostIslandApi {
  open(page?: string): Promise<void>;
  openBuiltin?(page: "todo" | "calendar" | "timer" | "agent" | "music" | "search"): Promise<void>;
  isListening?(service: string, event: string): boolean;
}

export interface WindowIslandApi extends HostIslandApi {
  collapse(): Promise<boolean>;
}

/** `ctx.services` in window code: read and call services provided in the host without providing new ones. */
export interface WindowServicesApi {
  get<S extends ServiceDefinitionLike>(definition: S): ServiceClient<S>;
  list(): ServiceEntry[];
  has(name: string): boolean;
  watch(listener: (services: ServiceEntry[]) => void): () => Promise<void>;
}

declare module "cordis" {
  /**
   * Combined host + window plugin context kept for backwards compatibility.
   * Prefer `HostContext` in host code (`fuyu.host`) and `WindowContext` in window/UI code (`fuyu.client`)
   * so host-only and window-only APIs are checked at compile time.
   */
  interface Context extends AppContext {
    dataDir: string;
    setTimeout(callback: (...args: any[]) => void, ms?: number, ...args: any[]): () => Promise<void>;
    setInterval(callback: (...args: any[]) => void, ms: number, ...args: any[]): () => Promise<void>;
    sleep(ms: number): Promise<void>;
    clients: {
      add(window: string, url: string): () => Promise<void>;
      handle(method: string, handler: (params: any, caller: { window: string }) => unknown): () => Promise<void>;
      publish(topic: string, data?: unknown): void;
    };
    commands: {
      register(
        commandId: string,
        handler: (args?: any) => unknown,
        meta?: { title?: Record<string, string>; keybinding?: string },
      ): () => Promise<void>;
      /**
       * From Fuyu 0.3.17-beta.6, for a command declared with `mode: "view"`: what the quick panel shows when the user
       * opens it, and again whenever a `filtering: "plugin"` search bar changes. Return a `list`, `grid`, `detail` or
       * `form` view within 10 seconds. Check `typeof ctx.commands.view === "function"` to support older Fuyu.
       * See docs/architecture/plugins/command-views.md.
       */
      view?(commandId: string, provider: (request: CommandViewRequest) => CommandView | Promise<CommandView>): () => Promise<void>;
      /** From Fuyu 0.3.17-beta.6: the user ran an action of this command's view; return where to go next, within 30 seconds. */
      onAction?(
        commandId: string,
        handler: (event: CommandActionEvent) => CommandActionResult | void | Promise<CommandActionResult | void>,
      ): () => Promise<void>;
      /** From Fuyu 0.3.17-beta.6: change the view `viewId` while it is on screen; `false` once it has closed. */
      update?(viewId: string, patch: CommandViewPatch): Promise<boolean>;
    };
    /**
     * From Fuyu 0.4.2-beta.1 a `config.json` that cannot be read fails with `file-unreadable` (try again later) or
     * `file-damaged` (no good copy; the user can reset the settings) instead of quietly returning the defaults.
     * Fuyu never moves or writes over a damaged `config.json` of a plugin that declares no `fuyu.config` form.
     */
    config: {
      get<T extends Record<string, any> = Record<string, Json>>(): T;
      set<T extends Record<string, any> = Record<string, Json>>(patch: Partial<T>, options?: PluginConfigSetOptions): Promise<T>;
      reset<T extends Record<string, any> = Record<string, Json>>(): Promise<T>;
      /** Reads the raw `config.json` object without schema filtering alongside ignored keys. */
      readRaw(): PluginConfigRawData;
      /** Explicitly deletes the specified keys (such as migrated legacy keys) from `config.json`. */
      clearKeys<T extends Record<string, any> = Record<string, Json>>(keys: string[]): Promise<T>;
      onChange<T extends Record<string, any> = Record<string, Json>>(listener: (values: T) => void): () => Promise<void>;
    };
    /**
     * From Fuyu 0.3.17-beta.6, host code only: a small key-value store of this plugin's own, which Fuyu syncs to the
     * user's other devices along with the settings. Keys are 1-128 characters, values are JSON, and one plugin keeps
     * at most 32 KB (`set` fails with `too-large` past it). Do not put secrets here: use `secrets/v1`. Files under
     * `ctx.dataDir` do not sync. Check `typeof ctx.storage?.get === "function"` to support older Fuyu.
     * From Fuyu 0.4.2-beta.1 a file that cannot be read fails with `file-unreadable` (try again later) or
     * `file-damaged` (no good copy; `clear()` starts empty) instead of quietly looking empty.
     */
    storage: PluginStorageApi;
    /**
     * Host code only: optional dehydration/rehydration hooks (`onSuspend` / `onResume`) for plugins with
     * `fuyu.idleUnload`. Snapshots are JSON-serialized in host memory (up to 64 KB UTF-8, 2000 ms timeout)
     * and cleared on disable, failure, or host restart. From Fuyu 0.3.18-beta.1: on an older
     * one even reading `ctx.lifecycle` throws, so set `engines.fuyu` to `>=0.3.18-beta.1`.
     */
    lifecycle: PluginLifecycleApi;
    /**
     * The app's current interface language (`"zh-CN"` or `"en"`). Window code can read it directly; host code lists
     * `"locale"` in `inject` (or as an optional injection to stay compatible with older versions of the app).
     */
    locale: PluginLocaleApi;
    http: {
      fetch: HttpFetch;
    };
    windows: {
      /**
       * Creates (or updates) an independent plugin window and returns its current state.
       * For `layer: "desktop"`, if the user explicitly turned off Desktop Widgets in
       * Settings → General → What shows on the desktop → Desktop Widgets (or disabled the
       * built-in Desktop Widgets feature), the window stays hidden and the returned state has
       * `visible: true` alongside read-only `suppressed: true`.
       */
      create(spec: PluginWindowSpec): Promise<PluginWindowState>;
      /**
       * Updates window properties. Position (`x`, `y`) uses Fuyu's stitched logical display space on Windows
       * mixed-DPI setups (identical to `physical / scaleFactor` on single/uniform-scale setups and macOS);
       * moving across DPI seams keeps the stored logical size intact.
       */
      update(id: string, patch: PluginWindowPatch): Promise<PluginWindowState>;
      show(id: string): Promise<PluginWindowState>;
      hide(id: string): Promise<PluginWindowState>;
      focus(id: string): Promise<PluginWindowState>;
      close(id: string): Promise<{ closed: boolean }>;
      /**
       * Returns open windows owned by this plugin. A `layer: "desktop"` window hidden by the
       * user's Desktop Widgets switch keeps `visible: true` and carries read-only `suppressed: true`.
       */
      list(): PluginWindowState[];
      /**
       * Subscribes to window events (`focused`, `moved`, `resized`, `closed`, `suppressed`, `restored`).
       * `restored` arrives after the plugin restarted and got back a window it opened before: the window is in
       * `list()` again, so read state that depends on open windows from there.
       */
      onEvent(listener: (event: PluginWindowEvent) => void): () => Promise<void>;
    };
    /**
     * Versioned services between plugins in the host (`timers/v1`). `provide` registers one until this plugin
     * stops; `get` returns a client whose methods find the current provider on every call. Users that need a
     * service list its name in `inject`, so they start only once it is there. See docs/architecture/plugins/v3-services.md.
     */
    services: ServicesApi;
    /**
     * Runs `callback` with a child context once every name in `deps` is there, and undoes it when one goes away;
     * the plugin itself starts without them. Use it for seams that may be missing, such as `search.sources` when
     * unified search is switched off or the app is older: an optional entry in the exported `inject` for a seam
     * nobody provides keeps the whole plugin waiting.
     */
    inject(deps: string[], callback: (ctx: Context) => void): unknown;
    /**
     * Unified search sources (`search.sources`, Fuyu with unified search). Register inside
     * `ctx.inject(["search.sources"], (inner) => inner.searchSources.register(spec))`. A source with `items`
     * hands over a list the island matches as the user types (pinyin and initials included); one with `search`
     * is asked on every input and answers within `timeoutMs`. Enter calls `run`, or copies the item's `copy`
     * when there is no `run`. Call `changed(id)` when a list changes. See docs/architecture/plugins/search.md.
     */
    searchSources: SearchSourcesApi;
    /**
     * Calls into the app's Rust side and hears its events (host only, reserved for `kind: "essential"` kernel
     * modules; for ordinary official and third-party plugins `call` and `on` fail with `forbidden`, and plugins
     * go through versioned services instead). Calls fail with `peer-gone` when Rust is not there and with `inactive`
     * when this plugin stops; listeners go away with the plugin.
     */
    rust: RustApi;
    host: {
      call<T = unknown>(method: string, params?: unknown): Promise<T>;
      on(topic: string, listener: (data: any) => void): () => Promise<void>;
    };
    /** From Fuyu 0.3.17-beta.6, window code only: keys that work while this plugin's own slot, layer or window has focus. */
    keys: KeysApi;
    slots: {
      /**
       * Puts a component into a slot of the window this code runs in. The slot must be one of that window's
       * (`island.*` and `side-dock.*` in the island), or the plugin fails with `no-slot`. An item with the id of an existing one
       * replaces it until this plugin stops. Extra fields are the slot's metadata (see `SLOTS` in
       * `@fuyu/plugin-base/protocol`).
       *
       * An `island.page/v1` page gets a button in the island's header, after the built-in pages: give it
       * `title` (a string, or `{ "zh-CN": "…", en: "…" }` picked by the interface language) and `icon` (a
       * component that takes `size` and `strokeWidth`). Without `title` the button uses the plugin's
       * `displayName`; without `icon`, the first letter of the title. `headerDot: false` keeps the page out of
       * the header, so only `Alt+number` and the page cycle reach it. `shortcutOrder` orders a plugin's pages
       * among plugin pages only; they always come after the built-in ones.
       *
       * An `island.collapsed/v1` item with `opens: "<page id>"` opens that page when it is clicked, or when it
       * has focus and Enter or Space is pressed; the host makes the whole item one focusable button. The id must
       * be one of this plugin's own `island.page/v1` pages: an id of another plugin's page or a built-in page is
       * ignored with a warning in the console. Clicks on the item's own buttons and links still go to them.
       *
       * An `island.collapsed/v1` item widens the collapsed island by the width it actually renders at, so
       * readings that change need no `width`. `width` (pixels, or a function of the bar's context) is a floor,
       * used until the item is measured. The island grows at once and shrinks only when the item is 32px
       * narrower, so a reading that changes every second does not resize the window back and forth. The bar grows
       * to at most 520px, or to the width the user stretched it to (up to what their display fits); past that
       * the island's own text gives way first, then the item is faded out at its right edge. Do not stretch the item with `width: 100%` or `flex: 1`: it is measured at its max-content
       * width.
       *
       * `island.widget/v1` is a block for the panels users build on the island. An item lists the `sizes` it can
       * draw (`"s"` 1×1, `"m"` 2×1, `"l"` 2×2, `"w"` 4×1 cells of 120px with 8px gaps, and `"bar"` when an
       * `island.collapsed/v1` item with the same id is its collapsed bar look) and gets `{ size, width, height }`
       * in pixels. Every `island.collapsed/v1` item without a widget counts as a widget that only has `"bar"`.
       * Users add widgets to their panels on the island or in Settings, which lists them under the plugin's name.
       * Give a widget a `label` (a string or `{ "zh-CN": ..., en: ... }`) and an `icon` (a component that draws
       * one `<svg>` with `currentColor`, taking `size`); without them Settings shows the plugin's name and a
       * puzzle piece. In a panel laid out by hand the box can be any size from the size's own cells up, so lay the
       * widget out from `width` and `height` rather than from `size` alone. A plugin adds at most 8 widgets.
       *
       * `side-dock.action/v1` puts a button on the quick strip of the side docks, after the strip's pages. Add it
       * from the island code: that code also runs in each side dock window. The item's `component` is the icon (it
       * gets `size` and `strokeWidth`, like a lucide icon), `label` names the button (a string or
       * `{ "zh-CN": ..., en: ... }`, the plugin's `displayName` when left out) and `run({ edge })` is called with
       * `"left"` or `"right"` when the button is clicked. The strip shows only in the three-stage side dock, at
       * most 6 plugin buttons, 2 per plugin. Older versions of Fuyu have no such slot and fail with `no-slot`.
       *
       * `settings.layout/v1` (experimental: list `"settings.layout/v1"` in `fuyu.experimental`) registers an
       * alternative outer layout shell for the Settings window. Provide `title` and `description` (`LocalizedText`),
       * and optionally `defaultSize: { width, height }` and `initialCategory`. The component receives
       * `SettingsLayoutProps` (`children`, `categories`, `groupLabels`, `activeCategory`, `onSelectCategory`,
       * `onFocusRow`, `search`, `layoutSwitch`, `titleAction`, `windowControls`, `devBar`, `featureSwitches`,
       * `whatsNew`, `env`). Mark your search `<input>` with `data-settings-search` so Cmd/Ctrl+F and Cmd/Ctrl+K
       * focus it automatically. Built-in `"classic"` is protected and cannot be replaced.
       *
       * `component` gets the slot's props (`SlotPropsMap[name]`, e.g. `IslandWidgetSlotProps`); most slots pass
       * none, so read state through `ctx`. See docs/plugins/services-and-slots.md for each slot.
       */
      add<Name extends string>(
        name: Name,
        item: Name extends keyof SlotPropsMap ? SlotItemFor<Name> : DynamicSlotItemInput,
      ): () => Promise<void>;
      /**
       * Opens a UI slot point declared in this plugin's `fuyu.slotPoints` so other plugins can contribute components
       * or views to it. Incoming props are filtered by the slot's `props` allowlist and each rendered item is wrapped
       * in an isolated error boundary so a failing contributor cannot crash the host. Each contribution stays mounted
       * across host re-renders (keyed by plugin + id) and re-renders only when an allowlisted prop changes. Sealing
       * guards against accidental misuse only: plugins share one JS realm, so a host that deliberately unwraps the
       * element during its own render can still reach the contributor's output and component.
       */
      define(name: string, spec?: SlotRule): DefinedSlotHandle;
    };
  }
}

type HostContextExcluded =
  | "host"
  | "keys"
  | "slots"
  | "island"
  | "inject"
  | "events"
  | "registry"
  | "std"
  | "set"
  | "accessor"
  | "mixin"
  | "runtime"
  | "waterfall"
  | "extend"
  | "isolate"
  | "intercept";

/**
 * Plugin context for host code (`fuyu.host`). Includes host-side APIs (`dataDir`, `setTimeout`, `setInterval`,
 * `sleep`, `services`, `clients`, `commands`, `config`, `storage`, `http`, `locale`, `windows`, `activities`,
 * `extensions`, `island.open`, `settings`, `tray`, `mcp`, `uri`, `process`, `searchSources`) and omits window-only APIs
 * (`host`, `keys`, `slots`, `island.collapse`). Besides those, a plugin's host code gets only `on`, `once`, `emit`,
 * `parallel`, `serial`, `bail`, `effect`, `provide`, `inject`, `plugin`, `use`, `get`, `logger` and
 * `reflect.provide`; the kernel's own members (`loader`, `registry`, `events`, `fiber`, `runtime`, `set`,
 * `accessor`, `extend` and the like) read as `undefined`, and event names must be plain strings outside
 * `internal/`, `loader/` and `plugin-base/`.
 */
export interface HostContext extends Omit<CordisContext, HostContextExcluded> {
  island: HostIslandApi;
  inject(deps: string[], callback: (ctx: HostContext) => void): unknown;
}

type WindowContextExcluded =
  | "dataDir"
  | "setTimeout"
  | "setInterval"
  | "sleep"
  | "clients"
  | "commands"
  | "config"
  | "storage"
  | "lifecycle"
  | "http"
  | "windows"
  | "activities"
  | "extensions"
  | "tray"
  | "mcp"
  | "uri"
  | "process"
  | "searchSources"
  | "rust"
  | "services"
  | "island"
  | "inject";

/**
 * Plugin context for window/UI code (`fuyu.client`). Includes window APIs (`host`, `keys`, `slots`, `locale`,
 * `services` client proxy, `island`, `settings`) and omits host-only APIs (`dataDir`, `config`, `storage`,
 * `http`, `windows`, `process`, etc.).
 */
export interface WindowContext extends Omit<CordisContext, WindowContextExcluded> {
  services: WindowServicesApi;
  island: WindowIslandApi;
  inject(deps: string[], callback: (ctx: WindowContext) => void): unknown;
}

export interface SettingsLayoutSize {
  readonly width: number;
  readonly height: number;
}

export interface SettingsLayoutMeta {
  readonly title: LocalizedText;
  readonly description?: LocalizedText;
  readonly defaultSize?: SettingsLayoutSize;
  readonly initialCategory?: string;
}

export interface SettingsLayoutCategory {
  readonly id: string;
  readonly label: string;
  readonly entryLabel?: string;
  readonly group: "basics" | "features" | "agents" | "extensions" | null;
  readonly parent?: string;
  readonly tabs?: readonly string[];
  readonly feature?: string;
  readonly icon: ComponentType<{ size?: number | string; strokeWidth?: number | string; className?: string }>;
  readonly available: boolean;
  readonly hidden: boolean;
  readonly pageWidth: "standard" | "wide";
  readonly unread: boolean;
}

export interface SettingsLayoutSearchHit {
  readonly page: string;
  readonly pageLabel: string;
  readonly title: string;
  readonly group?: string;
  readonly hint?: string;
}

export interface SettingsLayoutFeatureSwitch {
  readonly id: string;
  readonly categoryId: string;
  readonly label: string;
  readonly enabled: boolean;
  readonly available: boolean;
  toggle(next?: boolean): void;
}

export interface SettingsLayoutProps {
  readonly children: ReactNode;
  readonly activeCategory: string;
  readonly categories: readonly SettingsLayoutCategory[];
  readonly groupLabels: Readonly<Record<string, string>>;
  readonly pageTitle: string;
  readonly pageWidth: "standard" | "wide";
  readonly onSelectCategory: (categoryId: string) => void;
  readonly onFocusRow: (categoryId: string, rowTitle: string) => void;
  readonly search: (query: string) => readonly SettingsLayoutSearchHit[];
  readonly titleAction: ReactNode;
  readonly layoutSwitch: ReactNode;
  readonly windowControls: ReactNode;
  readonly devBar: ReactNode;
  readonly featureSwitches: readonly SettingsLayoutFeatureSwitch[];
  readonly whatsNew: {
    readonly unreadPages: ReadonlySet<string>;
    readonly markAllRead: () => void;
    readonly replay?: () => void;
  };
  readonly env: {
    readonly isMacOS: boolean;
    readonly locale: string;
    readonly tone: "dark" | "light";
    readonly reducedMotion: boolean;
    readonly entering: boolean;
  };
}
