import type { ViewDocument } from "@fuyu/plugin-view";

export type PluginSetupHint = string | { "zh-CN"?: string; en?: string };

export interface PluginSetupState {
  needed: boolean;
  hint?: PluginSetupHint | null;
}

export interface PluginUriOpenEvent {
  /** The part after `fuyu://plugin/<scope>/<name>/`, without the query; `""` for the plugin's own root. */
  path: string;
  /** The query parameters; a key given twice keeps the last value. */
  query: Record<string, string>;
  /** The whole link as it was opened. */
  url: string;
}

export type PluginActivityState = "running" | "waiting" | "success" | "failed";

export type PluginActivityIcon = "download" | "upload" | "build" | "test" | "deploy" | "sync" | "terminal" | "bell";

export interface PluginActivityButton {
  /** 1-32 lowercase letters, digits, `-` or `_`; different within one activity. */
  id: string;
  /** 1-24 characters. */
  label: string;
}

export interface PluginActivityFields {
  /** 1-120 characters. Needed by `start`. */
  title?: string;
  /** Up to 500 characters, shown on hover and in the notice; `null` or `""` clears it. */
  body?: string | null;
  /** Who it comes from, up to 40 characters; `start` fills in the plugin's display name when it is left out. */
  name?: string | null;
  /** 0 to 1; `null` when it is not known. */
  progress?: number | null;
  /** `waiting` puts it first on the island; `success` and `failed` end it. */
  state?: PluginActivityState;
  icon?: PluginActivityIcon | null;
  /** Up to 3; `[]` or `null` removes them. */
  buttons?: PluginActivityButton[] | null;
}

export interface PluginActivity {
  id: string;
  source: string;
  name: string;
  title: string;
  body: string | null;
  progress: number | null;
  state: PluginActivityState;
  icon: PluginActivityIcon | null;
  buttons: PluginActivityButton[];
  updatedAt: number;
}

export interface PluginMcpToolCall {
  /** Aborted when the agent cancels the call, the call runs out of time or the plugin stops. From Fuyu 0.4.2-beta.1. */
  signal?: AbortSignal;
}

export interface PluginMcpToolMeta {
  /** Shown in Fuyu's settings and to agents that show titles; a string or per language. Defaults to the name. */
  title?: string | { "zh-CN"?: string; en?: string };
  /** What the tool does and when an agent should use it, up to 1000 characters. Agents pick tools by this text. */
  description: string;
  /** JSON Schema of the arguments, with `type: "object"`; up to 6000 characters as JSON, 32 levels deep, 500 characters for each text and 80 for each name. A tool with more, or with hidden characters outside titles and descriptions, is left out with an error in the log. Defaults to no arguments. */
  inputSchema?: Record<string, unknown> & { type: "object" };
  /** `true` when the tool only reads. Agents are told so for official plugins only, because some skip asking the user then. */
  readOnly?: boolean;
}

export type PluginProcessErrorCode =
  | "binary-undeclared"
  | "binary-unsupported"
  | "binary-unavailable"
  | "too-many-processes"
  | "bad-arguments"
  | "restricted"
  | "experimental-required";

export interface PluginProcessRunOptions {
  /** Working directory; the plugin's data directory when left out. */
  cwd?: string;
  /** Added to a small base environment (PATH, the temp and home folders, the locale); the host's own variables are not passed on. */
  env?: Record<string, string>;
  /** Default 60000, at most 1800000. On timeout the process tree is ended and the result has `timedOut: true`. */
  timeoutMs?: number;
  stdin?: string | Uint8Array;
  /** Ends the process tree when aborted; the result has `aborted: true`. */
  signal?: { readonly aborted: boolean; addEventListener(type: "abort", listener: () => void): void };
  /** How `stdout` and `stderr` are returned; default `"utf8"`. */
  encoding?: "utf8" | "base64";
}

export interface PluginProcessRunResult {
  code: number | null;
  signal: string | null;
  stdout: string;
  stderr: string;
  timedOut: boolean;
  aborted: boolean;
  /** At most 16 MB of each stream is kept; `true` when some was cut. */
  truncated: boolean;
  durationMs: number;
}

export interface PluginProcessStatus {
  state: "ready" | "downloading" | "missing" | "failed" | "unsupported";
  reason?: string;
}

export type TrayCardTone = "neutral" | "accent" | "success" | "warning" | "danger" | "info";

/** A button or list action on a tray card. `command` is the id of one of this plugin's own commands (`fuyu.commands`). */
export interface TrayCardAction {
  command: string;
  label: string;
}

export type TrayStatusCard = {
  kind: "status";
  title?: string;
  /** The big line, up to 40 characters. */
  value: string;
  caption?: string;
  tone?: TrayCardTone;
};

export type TrayListCard = {
  kind: "list";
  title?: string;
  /** The first 5 items are shown. */
  items: { id: string; title: string; caption?: string; action?: TrayCardAction }[];
};

export type TrayControlsCard = {
  kind: "controls";
  title?: string;
  /** Only `button` is shown on the tray; other kinds (a phone card may carry `toggle` and `slider`) are skipped. The first 4 buttons are shown. */
  controls: { kind: "button"; id: string; label: string; command: string }[];
};

/**
 * What the tray card draws for a plugin: plain data, same kinds and field names as the phone's cards (`fuyu.mobile/v1`,
 * `SurfaceCard` in `fuyu-plugin/services`), so one card object can go to both: fields the tray does not draw
 * (`icon`, `staleAfterMs`, toggles, sliders) are dropped, and an action that names a `method` but no `command` is
 * dropped too. The tray never runs plugin code.
 */
export type TrayCard = TrayStatusCard | TrayListCard | TrayControlsCard | ViewDocument;

export type ExtensionContributionKind = "declarative" | "runtime";

export interface ExtensionPointSpec<Data = unknown> {
  /** Human-readable description of the extension point. */
  description?: string | { "zh-CN"?: string; en?: string };
  /** Optional lightweight JSON Schema subset validating both declarative (`fuyu.contributes`) and runtime (`ctx.extensions.contribute`) payloads. */
  schema?: Record<string, unknown>;
  /** Whether multiple contributions remain active together (default `true`). */
  multiple?: boolean;
  /** Allow an authorized replacement plugin (`fuyu.replaces`) to take over ownership of this extension point while keeping all existing contributions intact. */
  allowHandoff?: boolean;
  /** Optional service name associated with this extension point (used with `allowHandoff` so a plugin replacing that service can take over this point). */
  service?: string;
  /** Optional list of service names associated with this extension point. */
  services?: readonly string[];
  /** Called whenever the resolved contribution list changes. */
  onChange?: (entries: readonly ExtensionContributionEntry<Data>[]) => void;
  /** Called when ownership of this extension point is handed off to or restored from a replacement owner. */
  onHandoff?: (event: { active: boolean; owner: string; point: string }) => void;
}

export interface ExtensionContributionContext {
  readonly point: string;
  readonly id: string;
  readonly plugin: string;
  readonly caller: string;
}

export interface ExtensionContributionInput<Data = unknown, Payload = unknown, Result = unknown> {
  /** Unique contribution id within the contributing plugin (letters, digits, `.`, `_`, `:`, `-`). */
  id: string;
  /** Contribution metadata or payload validated against the point's `schema` when defined. */
  data?: Data;
  /** Optional declared command id (from `fuyu.commands`) invoked when the point owner calls `handle.invoke(id, payload)`. */
  command?: string;
  /** Optional runtime handler invoked when the point owner calls `handle.invoke(id, payload)`. Across restricted-host boundaries this is automatically bridged via reverse RPC. */
  handler?: (payload: Payload, context: ExtensionContributionContext) => Result | Promise<Result>;
  /** Sort order (ascending, default `0`). */
  order?: number;
}

export interface ExtensionContributionEntry<Data = unknown, Payload = unknown, Result = unknown> {
  readonly id: string;
  readonly plugin: string;
  readonly kind: ExtensionContributionKind;
  readonly data: Data;
  readonly order: number;
  readonly command?: string;
  /** Present on entries returned by `ExtensionPointHandle.list()` when the contribution has a runtime handler or bound command. */
  readonly invoke?: (payload?: Payload) => Promise<Result>;
}

export interface ExtensionPointHandle<Data = unknown, Payload = unknown, Result = unknown> {
  readonly point: string;
  readonly owner: string;
  readonly active: boolean;
  /** Lists all valid runtime and declarative (`fuyu.contributes`) contributions for this point. */
  list(): ExtensionContributionEntry<Data, Payload, Result>[];
  /** Invokes a contribution by its `id` (or `"<plugin>:<id>"`), waking dormant declarative contributors and bridging restricted-host callbacks automatically. */
  invoke(entryId: string, payload?: Payload): Promise<Result>;
  /** Subscribes to changes in the resolved contribution list; automatically cleaned up when this plugin stops. */
  onChange(listener: (entries: readonly ExtensionContributionEntry<Data, Payload, Result>[]) => void): () => Promise<void>;
  /** Removes this extension point definition (and restores a yielded owner when handed off). */
  dispose(): Promise<void>;
}

export interface ExtensionPointSummary {
  readonly point: string;
  readonly owner: string | null;
  readonly declaredBy: string | null;
  readonly description: string | { "zh-CN"?: string; en?: string } | null;
  readonly multiple: boolean;
  readonly defined: boolean;
  readonly count: number;
  readonly entries: readonly ExtensionContributionEntry[];
}

export type ExtensionContributeDispose = (() => Promise<void>) & { readonly ready?: Promise<unknown> };

export interface PluginExtensionsApi {
  /**
   * Defines an extension point that other plugins can extend declaratively (`fuyu.contributes`) or at runtime
   * (`ctx.extensions.contribute`). Third-party points must follow `<scope>.<point>/v<N>` unless covered by
   * `fuyu.replaces`. Automatically cleaned up when the defining plugin stops.
   */
  define<Data = unknown, Payload = unknown, Result = unknown>(
    pointName: string,
    spec?: ExtensionPointSpec<Data>,
  ): ExtensionPointHandle<Data, Payload, Result>;
  /**
   * Takes over consumption of a built-in or handoff-enabled extension point (typically by a plugin replacing the
   * corresponding service via `fuyu.replaces`). Equivalent to `define(pointName, { allowHandoff: true, ...spec })`.
   */
  consume<Data = unknown, Payload = unknown, Result = unknown>(
    pointName: string,
    spec?: ExtensionPointSpec<Data>,
  ): ExtensionPointHandle<Data, Payload, Result>;
  /**
   * Registers a runtime contribution to a built-in or third-party extension point. May be called before the
   * extension point is defined; validated against the point's schema when present (throwing `bad-contribution`
   * on mismatch) and automatically removed when the contributing plugin stops or crashes.
   */
  contribute<Data = unknown, Payload = unknown, Result = unknown>(
    pointName: string,
    entry: ExtensionContributionInput<Data, Payload, Result>,
  ): ExtensionContributeDispose;
  /** Lists all known extension points and their summaries, or the resolved entries of a single point. */
  list(): ExtensionPointSummary[];
  list<Data = unknown>(pointName: string): ExtensionContributionEntry<Data>[];
}

export interface AppContext {
  /**
   * The plugin's own page in Fuyu's settings. `open()` opens the settings window (or brings it to the front) on
   * this plugin's detail dialog, on its settings tab: the same place the gear on the plugin's row goes to. It
   * takes no arguments, because a plugin opens only its own settings; Fuyu fills in the plugin id. Window code
   * can call it in any window. Host code lists `settings` in `inject` and fails with `not-ready` while the island
   * window is not connected. Use it for a "Go to settings" button in an empty state, or when a notification
   * about a missing setting is clicked.
   */
  settings: {
    open(): Promise<void>;
    /**
     * Tells Fuyu whether this plugin still needs a setting before it is of any use (weather without a city, an
     * issue list without a repository). While `needed` is `true` and the plugin runs, its row on the plugin page
     * carries a "Needs setup" mark with a button that opens its settings, and the notice shown right after
     * installing it offers the same button. `hint` is one short line saying what is missing, as a string or per
     * language (`{ "zh-CN": "选一个城市", en: "Pick a city" }`); it is cut at 80 characters. Call it again with
     * `needed: false` once the setting is filled in, and the mark goes away. Call it on start and whenever the
     * setting changes: the last call wins, from host code or from any window, and the state is dropped when the
     * plugin stops. Host code lists `settings` in `inject`. Older versions of Fuyu have no `setup`, so call it
     * as `ctx.settings.setup?.(...)`.
     */
    setup(state: PluginSetupState): Promise<void>;
  };
  /**
   * Fuyu's island, as far as this plugin's own `island.page/v1` pages go. Fuyu fills in the plugin id, so a plugin
   * can only open and close its own pages.
   *
   * `open(page?)` shows the island if it is hidden in the tray or tucked at the screen edge, expands it and switches
   * to one of this plugin's island pages: `page` is the id the plugin registered the page under, and without it the
   * plugin's first island page opens. It fails with `not-owner` when `page` belongs to another plugin or to Fuyu,
   * with `not-found` when no island page has that id, and with `no-page` when this plugin has no island page right
   * now. Window code can call it in any window. Host code lists `island` in `inject`; there `ctx.island` has only
   * `open`, and it fails with `not-ready` while the island window is not connected.
   *
   * `collapse()` collapses the island only when it is expanded on one of this plugin's pages, and resolves `true`.
   * Otherwise it leaves the island alone and resolves `false`, so a plugin never closes a page the user is reading.
   * Window code only. Use it after the user picks something on your page, like an app launcher that closes once the
   * app starts.
   */
  island: {
    open(page?: string): Promise<void>;
    collapse(): Promise<boolean>;
  };
  /**
   * Live activities: ongoing work this plugin shows on the island (a sync, an upload, a build it watches) with an
   * optional progress bar and up to 3 buttons. The same activities as Fuyu's local API (`/v1/activities`) and the
   * `fuyu activity` command, kept apart per plugin: ids are this plugin's own (another plugin, or a script, can use
   * the same id without touching yours), and only this plugin hears its buttons. Host code only: list `activities`
   * in `inject`; a window asks its own host part through `ctx.clients.handle`.
   *
   * `start(id, fields)` shows it (needs `title`; on an id that is already there it updates it); `update(id, fields)`
   * changes only the fields given; `end(id, fields?)` marks it `success` (the default, progress goes to 1) or
   * `failed` and removes its buttons, and it leaves the island 10 seconds later; `remove(id)` takes it off at once
   * and resolves `{ removed: false }` for an id that is not there. An activity not updated for an hour goes away.
   * `id` is 1-64 letters, digits, `-`, `_` or `.`.
   *
   * `onPress(listener)` hears `{ id, button }` when the user presses one of this plugin's buttons; it is removed
   * when the plugin stops. Pressing does not change the activity: update or end it yourself.
   *
   * Limits: 8 activities per plugin at once (a 9th `start` fails with `limit`), 300 updates a minute (also
   * `limit`), so update on real changes, not on every byte. Calls fail with `not-ready` while Messages are switched
   * off in Fuyu, and with `bad-params` naming the field that is wrong. When the user mutes this plugin's notices,
   * its activities are not shown either. Everything is taken off the island when the plugin stops.
   */
  activities: {
    start(id: string, fields: PluginActivityFields & { title: string }): Promise<{ activity: PluginActivity; created: boolean }>;
    update(id: string, fields: PluginActivityFields): Promise<{ activity: PluginActivity; created: boolean }>;
    end(id: string, fields?: Omit<PluginActivityFields, "state" | "buttons"> & { state?: "success" | "failed" }): Promise<{ activity: PluginActivity; created: boolean }>;
    remove(id: string): Promise<{ removed: boolean; state?: PluginActivityState }>;
    list(): Promise<{ activities: PluginActivity[] }>;
    onPress(listener: (event: { id: string; button: string }) => void): () => void;
  };
  /**
   * A status card in Fuyu's tray card (the menu bar card on a Mac). Host code only: list `tray` in `inject` and
   * `"tray-menu.card/v1"` in `fuyu.slots`. Fuyu keeps the card; the tray window only draws it, so nothing of this
   * plugin runs when the user opens the tray card.
   *
   * `card.set(card)` replaces this plugin's card (`status`: a big value and a caption; `list`: up to 5 rows that
   * can each carry one button; `controls`: up to 4 buttons). A button names one of this plugin's own commands
   * (`fuyu.commands`) and runs it like any command; it carries no arguments. `card.clear()` takes the card off.
   * Calls within a second of the last one are held and only the newest goes out, and a card equal to the last one
   * sent is not sent again, so call it on every change without worrying about the rate. It resolves
   * `{ sent: boolean }` (`queued: true` when held).
   *
   * The card is off for the user until they turn it on under Settings > General > the tray card style, one switch
   * per plugin, so do not rely on it being seen. At most 4 plugins have a card at a time (a fifth `set` fails with
   * `limit`); a plugin without the slot in `fuyu.slots` fails with `no-slot`, a malformed card with `bad-params`
   * naming the field. The card is taken off when the plugin stops. While the tray icon is hidden the card cannot
   * be opened.
   */
  tray: {
    card: {
      set(card: TrayCard): Promise<{ sent: boolean; queued?: true }>;
      clear(): Promise<unknown>;
    };
  };
  /**
   * Tools this plugin offers to AI agents through Fuyu's MCP server (`fuyu mcp`), next to Fuyu's own tools. An agent
   * set up with Fuyu in Settings > Local API sees each tool as `<plugin>-<mark>__<name>`: the plugin id in
   * lowercase letters, digits and `_`, and a mark made from the id so that no two plugins share a name (official
   * plugins have no mark, for example `fuyu_weather__forecast`), and calls it with arguments that match
   * `inputSchema`. Host code only: list `mcp` in `inject`.
   *
   * `tool(name, meta, handler)` registers one; it goes away when the plugin stops, or when the returned function is
   * called. `name` is 1-40 lowercase letters, digits or `_`, starting with a letter, and different within this
   * plugin; a plugin has at most 16 tools. `handler(args)` gets the arguments as an object and returns what the agent
   * reads: a string as it is, anything else as JSON, nothing as "Done."; at most 100000 characters. A thrown error
   * goes back to the agent as a failed call with its message. A call may take up to 120 seconds; from Fuyu
   * 0.4.2-beta.1 the handler also gets `{ signal }`, aborted when the agent cancels, the time is up or the plugin
   * stops, and the agent hears back at once.
   *
   * From Fuyu 0.4.2-beta.1 tools reach agents from every plugin the user installed; earlier versions listed none of
   * them. The user sees every tool in Settings > Local API and can switch each one on or off: tools of official
   * plugins start on, tools of all other plugins, development plugins included, start off. The description an agent
   * reads starts with the plugin's name and id, and control characters are taken out. Tools work only while the local
   * API is on. Agents usually read the tool list when they start, so a tool registered later shows up the next time
   * the agent starts. Check the arguments yourself: agents can send anything.
   */
  mcp: {
    tool(name: string, meta: PluginMcpToolMeta, handler: (args: Record<string, unknown>, call?: PluginMcpToolCall) => unknown): () => void;
  };
  /**
   * Experimental (list `"uri"` in `fuyu.experimental`): deep links to this plugin. Fuyu hands
   * `fuyu://plugin/<scope>/<name>/<path>?<query>` to the plugin it names once the plugin is installed and on; the first
   * link from outside asks the user before it is passed on. Host code only: list `uri` in `inject`, and add
   * `"uri:<path>"` (or `"uri:*"`) to `fuyu.activation` to start the plugin when such a link opens.
   *
   * `onOpen(listener)` hears every link to this plugin, removed when the plugin stops or the returned function is
   * called. Treat `path` and `query` as untrusted input: anyone can open a link.
   */
  uri: {
    onOpen(listener: (event: PluginUriOpenEvent) => void): () => void;
  };
  /**
   * Experimental from Fuyu 0.3.17-beta.6 (list `"process"` in `fuyu.experimental` and in `inject`): runs a program
   * declared in `fuyu.binaries`, or a runtime declared in `fuyu.runtimes` (`"python"`). Fuyu downloads each binary by
   * its sha256 for this computer, shares it between plugins, and checks the hash before it runs. Arguments go to the
   * program as they are, with no shell. Every run is written to the plugin's access record. A plugin installed by
   * hand cannot run anything until the user trusts it (`restricted`). Errors carry a `code` (`PluginProcessErrorCode`).
   * See docs/architecture/plugins/companion-binaries.md.
   *
   * `status(name)` says whether the program is ready, still downloading, or failed (with the reason).
   */
  process: {
    run(name: string, args?: string[], options?: PluginProcessRunOptions): Promise<PluginProcessRunResult>;
    status(name: string): PluginProcessStatus;
  };
  /**
   * First-class extension point registry (from Fuyu 0.3.18-beta.1, host code only: list `"extensions"` in `inject`).
   * Lets built-in and third-party plugins define typed extension points (`define`), contribute handlers or commands
   * with automatic lifecycle cleanup (`contribute`), discover static `fuyu.contributes` entries from dormant plugins,
   * and invoke contributors across main and restricted hosts.
   */
  extensions: PluginExtensionsApi;
}

export type PluginWindowAnchor = "cursor";

export interface PluginWindowInteractiveRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

declare module "../index.mjs" {
  interface PluginWindowSpec {
    /** Prevent clicking or showing this window from stealing focus from the foreground application (converts to NSPanel on macOS and applies WS_EX_NOACTIVATE on Windows). */
    nonActivating?: boolean;
    /** Float above fullscreen apps and Spaces. Requires `"windows:above-fullscreen"` in `fuyu.permissions` and cannot be combined with `layer: "desktop"`. */
    aboveFullscreen?: boolean;
    /** Hide the default overlay header chrome while keeping host fallback close shortcuts (Escape / Mod+W) and window list management. */
    frameless?: boolean;
    /** Exclude the window contents from screenshots and screen recordings. */
    contentProtected?: boolean;
    /** Window opacity in the range `0.15` to `1.0`. */
    opacity?: number;
    /** Target display identifier (for example `"primary"`, a display id from `system-control/v1` / `windows.manage/v1`, or a monitor name). */
    displayId?: string | null;
    /** Anchor the window position near the current cursor location, clamped inside the display work area. */
    anchor?: PluginWindowAnchor | null;
    /** Local clickable rectangles in logical window pixels; areas outside these rectangles pass mouse events through. Pass `[]` or `null` to clear. */
    interactiveRects?: PluginWindowInteractiveRect[] | null;
    focusable?: boolean;
    ownerWidgetInstanceId?: string | null;
  }

  interface PluginWindowPatch {
    nonActivating?: boolean;
    aboveFullscreen?: boolean;
    frameless?: boolean;
    contentProtected?: boolean;
    opacity?: number;
    displayId?: string | null;
    anchor?: PluginWindowAnchor | null;
    interactiveRects?: PluginWindowInteractiveRect[] | null;
    focusable?: boolean;
  }
}
