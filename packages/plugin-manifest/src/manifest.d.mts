import type { PluginMascotAsset, PluginSoundPackAsset, PluginThemeAsset } from "./assets.mjs";
import type { PluginBinary, PluginRuntimes } from "./binaries.mjs";
import type { PluginExtensionPoint } from "./extensions.mjs";
import type { FileHandler } from "./fileHandlers.mjs";
import type { SemanticPayloadType } from "./intents.mjs";
import type { PluginSlotPoint } from "./slotPoints.mjs";

export type LocalizedText = Record<string, string>;

export type PluginKind = "island" | "desktop-widget" | "hybrid";

export type PluginSurfaceName = "macos-widget";

export type PluginIsolationMode = "worker" | "process";

export type DesktopWidgetSizeName = "s" | "m" | "l" | "w" | "xl";

export interface PluginDesktopWidgetsMeta {
  defaultSize?: DesktopWidgetSizeName;
  resizable?: boolean;
  supportsFrameless?: boolean;
  lockChrome?: boolean;
  widgets?: string[];
}

export type SystemControlWritePermission = "system:audio" | "system:display" | "system:power" | "system:apps" | "system:radio";

export type PointerMonitorPermission = "pointer:region" | "pointer:global";

export type ComputerControlPermission = "computer:read" | "computer:control";

export type InputPermission = "input:simulate";

export type McpClientPermission = "mcp:client";

export type SelectionPermission = "selection:read";

export type WindowsManagePermission = "windows:read" | "windows:write" | "windows:above-fullscreen";

export type NotificationsPermission = "notifications:show";

export type DesktopWidgetPermission = "desktop:bounds" | "desktop:layout" | "desktop:media";

export type SettingsKvPermission = "settings:desktop-widgets";

export type ClipboardPermission = "clipboard:rich";

export type CapturePermission = "capture:screen";

export type OcrPermission = "ocr:read";

export type DragPermission = "drag:files";

export type BiometricsPermission = "biometrics:authenticate";

export type AgentTranscriptPermission = "agents:transcript";

export type IslandSurfacePermission =
  | "island:surface-elevated"
  | "island:surface-force-reveal"
  | "island:surface-urgent-page"
  | "island:surface-status";

export type PluginPermission =
  | "approvals:read"
  | "approvals:decide"
  | "approvals:submit"
  | "system:read"
  | SystemControlWritePermission
  | PointerMonitorPermission
  | ComputerControlPermission
  | InputPermission
  | McpClientPermission
  | SelectionPermission
  | WindowsManagePermission
  | NotificationsPermission
  | DesktopWidgetPermission
  | SettingsKvPermission
  | ClipboardPermission
  | CapturePermission
  | OcrPermission
  | DragPermission
  | BiometricsPermission
  | AgentTranscriptPermission
  | IslandSurfacePermission;

export type MobileSurfaceLevelName = "read" | "write" | "control";

export interface PluginMobileSurface {
  id: string;
  level: MobileSurfaceLevelName;
  methods?: string[];
  events?: string[];
  view?: string;
  staleAfterMs?: number;
}

export interface PluginMobileMeta {
  surfaces: PluginMobileSurface[];
}

export interface PluginCommandWhen {
  /** Only fire this command's global keybinding when the foreground app name or executable matches one of these entries (case-insensitive). */
  app?: string[];
}

export interface PluginCommand {
  id: string;
  title: LocalizedText;
  keybinding?: string;
  menus?: ("island" | "tray")[];
  /** External surfaces (such as `"macos-widget"`) allowed to bind and trigger this command; must also be listed in `fuyu.surfaces`. */
  surfaces?: PluginSurfaceName[];
  /** `"view"` (from Fuyu 0.3.17-beta.6): Enter in the quick panel opens the view the host code gives with `ctx.commands.view`. Older Fuyu runs the command instead. */
  mode?: PluginCommandMode;
  /** Listed at the bottom of the quick panel when nothing else matches, with what the user typed; at most 2 per plugin. */
  fallback?: boolean;
  /** More words the quick panel matches this command by; at most 16. */
  keywords?: string[];
  /** Reveal and focus the island window when this command's global keybinding fires. */
  focusIsland?: boolean;
  /** Capture the foreground app's selected text atomically when this command's global keybinding fires and pass `{ text }` in command args. Requires `"selection:read"` in `fuyu.permissions` and user grant. */
  captureSelection?: boolean;
  /** Conditions under which this command's global keybinding fires. */
  when?: PluginCommandWhen;
  /** Semantic payload types this command can consume via `intents/v1` (at most 8). */
  accepts?: SemanticPayloadType[];
  /** Semantic payload types this command produces when executed (at most 8). */
  produces?: SemanticPayloadType[];
}

export type PluginCommandMode = "run" | "view";

export interface PluginScreenshot {
  path: string;
  caption?: LocalizedText;
}

export interface AppManifest {
  manifest: 1;
  kind?: PluginKind;
  displayName: LocalizedText;
  description: LocalizedText;
  icon: string;
  categories: string[];
  screenshots?: PluginScreenshot[];
  preview?: boolean;
  platforms?: Array<"windows" | "macos" | "linux">;
  /** Native external surfaces this plugin publishes `fuyu-view/v1` snapshots to (for example `["macos-widget"]`). */
  surfaces?: PluginSurfaceName[];
  host?: string;
  isolation?: PluginIsolationMode;
  client?: Record<string, string>;
  inject?: { required?: string[]; optional?: string[] };
  /** Hard dependencies: plugin names mapped to semver ranges; this plugin waits until every entry is installed, enabled, and compatible. */
  requires?: Record<string, string>;
  /** Soft dependencies: foundation plugins this plugin enhances when installed, enabled, and compatible; runs normally without them. */
  enhances?: Record<string, string>;
  provides?: string[];
  replaces?: string[];
  slots?: string[];
  /** Custom UI slot points declared by this plugin (`<scope>.<slot>/v<N>` for third-party plugins, or granted legacy slots for official foundation plugins). */
  slotPoints?: Record<string, PluginSlotPoint>;
  /** Custom extension points declared by this plugin (`<scope>.<point>/v<N>` for third-party plugins). */
  extensionPoints?: Record<string, PluginExtensionPoint>;
  /** Static JSON contributions targeting built-in or third-party extension points without activating the host code until invoked. */
  contributes?: Record<string, unknown[]>;
  commands?: PluginCommand[];
  network?: string[];
  permissions?: PluginPermission[];
  config?: string;
  desktopWidgets?: PluginDesktopWidgetsMeta;
  mobile?: PluginMobileMeta;
  experimental?: string[];
  nodeApis?: string[];
  builtWith?: string;
  activation?: string[];
  /** From Fuyu 0.3.17-beta.6: programs Fuyu downloads by sha256 for `ctx.process.run`. See docs/architecture/plugins/companion-binaries.md. */
  binaries?: Record<string, PluginBinary>;
  /** From Fuyu 0.3.17-beta.6: language runtimes Fuyu prepares (Python through uv). */
  runtimes?: PluginRuntimes;
  /** Files this plugin can handle: dropped on the island, offered in the system "Open with" list and the "Handle with Fuyu…" context-menu entry (both only after the user turns on system integration). Each handler runs one of `commands` with `args: { files: string[]; source: "drop" | "open-with" | "context-menu" }`. See docs/plugins/file-handlers.md. */
  fileHandlers?: FileHandler[];
  /** Declarative theme JSON presets contributed by this plugin (no host/client JS required; at most 16). */
  themes?: PluginThemeAsset[];
  /** Declarative pixel or vector mascots contributed by this plugin (no host/client JS required; at most 8). */
  mascots?: PluginMascotAsset[];
  /** Declarative sound packs contributed by this plugin (no host/client JS required; at most 8). */
  soundPacks?: PluginSoundPackAsset[];
  [unknown: string]: unknown;
}

export interface PluginManifest {
  name: string;
  version: string;
  type: "module";
  description?: string;
  author?: string | { name: string; email?: string; url?: string };
  license: string;
  homepage?: string;
  repository: string | { type?: string; url: string; directory?: string };
  bugs?: string | { url?: string; email?: string };
  funding?: string | { type?: string; url: string } | Array<string | { type?: string; url: string }>;
  keywords?: string[];
  files?: string[];
  engines: Record<string, string>;
  [key: string]: unknown;
}

export interface ValidateManifestOptions {
  appKey?: string;
  officialScope?: string;
  official?: boolean;
  stage?: "source" | "built";
  appVersion?: string;
  allowExperimental?: boolean;
  categories?: readonly string[];
  builtin?: boolean;
  slotGrants?: Readonly<Record<string, readonly string[]>>;
}

export interface ManifestIssue {
  path: string;
  code: string;
  message: string;
}

export interface ValidateManifestResult {
  ok: boolean;
  errors: ManifestIssue[];
  warnings: ManifestIssue[];
  manifest: PluginManifest | null;
  app: AppManifest | null;
}

export declare const DEFAULT_APP_KEY: "fuyu";
export declare const DEFAULT_OFFICIAL_SCOPE: "fuyu";
export declare const MANIFEST_VERSION: 1;
export declare const REQUIRED_LOCALES: readonly string[];
export declare const DEFAULT_CATEGORIES: readonly string[];
export declare const PLATFORMS: readonly ["windows", "macos", "linux"];
export declare const PLUGIN_SURFACES: readonly PluginSurfaceName[];
export declare const COMMAND_MENUS: readonly ["island", "tray"];
export declare const COMMAND_MODES: readonly ["run", "view"];
export declare const MAX_FALLBACK_COMMANDS: number;
export declare const MAX_COMMAND_KEYWORDS: number;
export declare const MAX_COMMAND_WHEN_APPS: number;
export declare const PLUGIN_KINDS: readonly PluginKind[];
export declare const ISOLATION_MODES: readonly PluginIsolationMode[];
export declare const DESKTOP_WIDGET_SIZES: readonly DesktopWidgetSizeName[];
export declare const SYSTEM_WRITE_PERMISSIONS: readonly SystemControlWritePermission[];
export declare const COMPUTER_PERMISSIONS: readonly ComputerControlPermission[];
export declare const INPUT_PERMISSIONS: readonly InputPermission[];
export declare const MCP_PERMISSIONS: readonly McpClientPermission[];
export declare const SELECTION_PERMISSIONS: readonly SelectionPermission[];
export declare const WINDOWS_PERMISSIONS: readonly WindowsManagePermission[];
export declare const NOTIFICATION_PERMISSIONS: readonly NotificationsPermission[];
export declare const DESKTOP_PERMISSIONS: readonly DesktopWidgetPermission[];
export declare const SETTINGS_KV_PERMISSIONS: readonly SettingsKvPermission[];
export declare const BIOMETRICS_PERMISSIONS: readonly BiometricsPermission[];
export declare const AGENT_TRANSCRIPT_PERMISSIONS: readonly AgentTranscriptPermission[];
export declare const ISLAND_SURFACE_PERMISSIONS: readonly IslandSurfacePermission[];
export declare const PERMISSIONS: readonly PluginPermission[];
export declare const MAX_SCREENSHOTS: number;
export declare const MOBILE_LEVELS: readonly MobileSurfaceLevelName[];
export declare const MAX_MOBILE_SURFACES: number;
export declare const MAX_MOBILE_MEMBERS: number;
export declare const MOBILE_SURFACE_ID: RegExp;
export declare const MOBILE_MEMBER: RegExp;
export declare const GENERATED_FIELDS: readonly ["nodeApis", "builtWith"];
export declare const NPM_FIELDS: readonly string[];
export declare const APP_FIELDS: readonly string[];

export declare function isSafeRelativePath(path: unknown): boolean;

export declare function validateManifest(pkg: unknown, options?: ValidateManifestOptions): ValidateManifestResult;
