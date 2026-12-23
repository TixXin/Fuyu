import type { ComponentType } from "react";
import type { LocalizedText, SlotName } from "./protocol.mjs";
import type { SettingsLayoutMeta, SettingsLayoutProps } from "./index.mjs";
import type { PluginConfigSchema } from "./services.mjs";

type NoSlotProps = Readonly<Record<never, never>>;

export interface SlotIconProps {
  size?: number;
  strokeWidth?: number;
  absoluteStrokeWidth?: boolean;
  className?: string;
}

export type SlotIcon = ComponentType<SlotIconProps>;

/** An island page gets no props: read state through `ctx` and the plugin's own host methods. */
export type IslandPageSlotProps = NoSlotProps;

export interface IslandHeaderSlotProps {
  /** The page the expanded island shows: a built-in page name, or the id of a plugin's `island.page/v1` page. */
  readonly page: string;
}

export interface IslandCollapsedSlotProps {
  /**
   * `false` while nobody can see the collapsed bar: the island is expanded, tucked away, a column at the side of the
   * screen or hidden, or the displays are asleep. An item with `group: "gauges"` is drawn in that column too, so there
   * it stays `true`. Keep rendering the same thing, but stop work that only feeds it, and
   * refresh when it turns `true` again. Fuyu before 0.4.1-beta.3 leaves it out: treat a missing value as visible.
   */
  readonly visible?: boolean;
}

export interface IslandCollapsedCenterSlotProps {
  /** `true` while the island is hidden, tucked or idle long enough that animations should stop. */
  readonly paused: boolean;
  /** The height of the center lane in pixels. */
  readonly size: number;
}

export type IslandWidgetSize = "bar" | "s" | "m" | "l" | "w";
export type IslandWidgetPanelSize = Exclude<IslandWidgetSize, "bar">;

export interface IslandWidgetSlotProps {
  readonly size: IslandWidgetPanelSize;
  /** Content width in pixels, the cell padding already taken off. */
  readonly width: number;
  /** Content height in pixels, the cell padding already taken off. */
  readonly height: number;
  readonly surface?: "island" | "desktop";
  readonly visible?: boolean;
  readonly reducedMotion?: boolean;
  readonly powerMode?: "normal" | "saver";
}

export type DesktopWidgetSize = "s" | "m" | "l" | "w" | "xl";
export type DesktopWidgetChrome = "card" | "glass" | "frameless";

export interface DesktopWidgetSlotProps {
  readonly instanceId: string;
  readonly width: number;
  readonly height: number;
  readonly size: DesktopWidgetSize;
  readonly surface: "desktop";
  readonly visible: boolean;
  readonly reducedMotion: boolean;
  readonly powerMode: "normal" | "saver";
  readonly chrome: DesktopWidgetChrome;
  readonly config: Readonly<Record<string, unknown>>;
  updateConfig(patch: Record<string, unknown>): void;
  /** Card position on its screen's canvas, in CSS pixels from the top-left corner. */
  readonly x: number;
  readonly y: number;
  /** True while the user has locked desktop widget positions; requestBounds is refused then. */
  readonly locked: boolean;
  /**
   * Ask to move or resize this card. Needs "desktop:bounds" in fuyu.permissions.
   * At most 10 calls per card every 10 seconds. The host snaps to the 16px grid,
   * keeps the card inside the screen and its resizable bounds, and never lets it
   * overlap another card: a spot that would overlap moves to the nearest free one,
   * and with no free spot nothing changes.
   */
  requestBounds(patch: DesktopWidgetBoundsPatch): DesktopWidgetBoundsResult;
}

export interface DesktopWidgetBoundsPatch {
  x?: number;
  y?: number;
  width?: number;
  height?: number;
}

/**
 * `clamped`: applied, but the rect differs from what was asked (grid, screen edge,
 * size bounds, or moved off another card). The others mean nothing changed.
 */
export type DesktopWidgetBoundsReason = "locked" | "rate-limited" | "overlap-rejected" | "clamped" | "permission-undeclared";

export interface DesktopWidgetBoundsResult {
  readonly applied: boolean;
  readonly reason?: DesktopWidgetBoundsReason;
  readonly rect: { readonly x: number; readonly y: number; readonly width: number; readonly height: number };
}

export type DesktopWidgetAnchor = "top-right" | "top-left" | "bottom-right" | "bottom-left" | "center";

export type IslandAlertSlotProps = NoSlotProps;
export type IslandNoticeSlotProps = NoSlotProps;
export type IslandLineSlotProps = NoSlotProps;
export type IslandSideSlotProps = NoSlotProps;
export type IslandOverlaySlotProps = NoSlotProps;
export type IslandRunnerSlotProps = NoSlotProps;
export type IslandDevSlotProps = NoSlotProps;
export type SideDockActionSlotProps = SlotIconProps;
export type SettingsCategorySlotProps = NoSlotProps;
export type SettingsSectionSlotProps = NoSlotProps;
export type SettingsRunnerSlotProps = NoSlotProps;
export type SettingsLayoutSlotProps = SettingsLayoutProps;

export interface PluginWindowViewSlotProps {
  /** The id the host code gave `ctx.windows.create`. */
  readonly windowId: string;
  readonly kind?: string;
  readonly title: string;
}

/** The props each slot passes to an item's `component`. */
export interface SlotPropsMap {
  "island.page/v1": IslandPageSlotProps;
  "island.header/v1": IslandHeaderSlotProps;
  "island.collapsed/v1": IslandCollapsedSlotProps;
  "island.collapsed-center/v1": IslandCollapsedCenterSlotProps;
  "island.widget/v1": IslandWidgetSlotProps;
  "desktop.widget/v1": DesktopWidgetSlotProps;
  "island.alert/v1": IslandAlertSlotProps;
  "island.notice/v1": IslandNoticeSlotProps;
  "island.line/v1": IslandLineSlotProps;
  "island.side/v1": IslandSideSlotProps;
  "island.overlay/v1": IslandOverlaySlotProps;
  "island.runner/v1": IslandRunnerSlotProps;
  "island.dev/v1": IslandDevSlotProps;
  "side-dock.action/v1": SideDockActionSlotProps;
  "settings.category/v1": SettingsCategorySlotProps;
  "settings.section/v1": SettingsSectionSlotProps;
  "settings.runner/v1": SettingsRunnerSlotProps;
  "settings.layout/v1": SettingsLayoutSlotProps;
  "plugin-window.view/v1": PluginWindowViewSlotProps;
}

export interface IslandCollapsedShownContext {
  readonly [key: string]: unknown;
}

export interface IslandCollapsedCenterContext extends IslandCollapsedCenterSlotProps {
  readonly [key: string]: unknown;
}

export interface IslandNoticeSourcesContext {
  readonly [key: string]: unknown;
}

export interface SettingsAvailableContext {
  readonly [key: string]: unknown;
}

export interface IslandPageSlotMeta {
  title?: LocalizedText;
  icon?: SlotIcon;
  shortcutOrder?: number;
  headerDot?: boolean;
  enabled?: boolean | ((context: Readonly<Record<string, unknown>>) => boolean);
  fallback?: boolean;
  fold?: boolean;
}

export interface IslandHeaderSlotMeta {
  enabled?: boolean | ((context: IslandHeaderSlotProps) => boolean);
}

export interface IslandCollapsedSlotMeta {
  group?: "gauges";
  width?: number | ((context: IslandCollapsedShownContext) => number);
  hideable?: boolean;
  shown?: (context: IslandCollapsedShownContext) => boolean;
  opens?: string;
  label?: LocalizedText;
}

export interface IslandCollapsedCenterSlotMeta {
  width?: number | ((context: IslandCollapsedCenterContext) => number);
  shown?: (context: IslandCollapsedCenterContext) => boolean;
}

export interface IslandWidgetSlotMeta {
  sizes: readonly IslandWidgetSize[];
  label?: LocalizedText;
  group?: string;
  icon?: SlotIcon;
}

export interface DesktopWidgetSlotMeta {
  label?: LocalizedText;
  description?: LocalizedText;
  icon?: SlotIcon;
  sizes?: readonly DesktopWidgetSize[];
  defaultSize?: DesktopWidgetSize;
  /** Size of a newly added card, used instead of the defaultSize box; kept within resizable and the host limits. */
  defaultDimensions?: { width: number; height: number };
  /** Where a newly added card goes first; it still moves off other cards. */
  defaultAnchor?: DesktopWidgetAnchor;
  resizable?: { minWidth: number; minHeight: number; maxWidth?: number; maxHeight?: number; step?: number };
  defaultChrome?: DesktopWidgetChrome;
  lockChrome?: boolean;
  allowCustomBackdrop?: boolean;
  multipleInstances?: boolean;
  configSchema?: PluginConfigSchema;
}

export interface IslandAlertSlotMeta {
  /** What the alert shows in the box under the island; `component` is the left wing, `trailing` the right one. */
  popup: ComponentType<IslandAlertSlotProps>;
  trailing?: ComponentType<IslandAlertSlotProps>;
}

export interface IslandNoticeSlotMeta {
  /** The buttons at the end of the strip; `component` is the text. */
  actions: ComponentType<IslandNoticeSlotProps>;
  /** Asked whenever the island renders; the first item that answers `true` takes the strip. */
  active?: (sources: IslandNoticeSourcesContext) => boolean;
}

export interface SideDockActionSlotMeta {
  label?: LocalizedText;
  run(context: { edge: "left" | "right" }): void | Promise<void>;
}

export interface SettingsCategorySlotMeta {
  group?: "basics" | "features" | "agents" | "extensions" | null;
  icon?: SlotIcon;
  tabs?: readonly string[];
  available?: (context: SettingsAvailableContext) => boolean;
  feature?: string;
  aliases?: readonly string[];
}

export interface SettingsSectionSlotMeta {
  category: string;
}

export interface PluginWindowViewSlotMeta {
  windowId?: string;
  title?: string;
}

/** The metadata fields each slot reads from an item, besides `id`, `order` and `component`. */
export interface SlotMetaMap {
  "island.page/v1": IslandPageSlotMeta;
  "island.header/v1": IslandHeaderSlotMeta;
  "island.collapsed/v1": IslandCollapsedSlotMeta;
  "island.collapsed-center/v1": IslandCollapsedCenterSlotMeta;
  "island.widget/v1": IslandWidgetSlotMeta;
  "desktop.widget/v1": DesktopWidgetSlotMeta;
  "island.alert/v1": IslandAlertSlotMeta;
  "island.notice/v1": IslandNoticeSlotMeta;
  "island.line/v1": NoSlotProps;
  "island.side/v1": NoSlotProps;
  "island.overlay/v1": NoSlotProps;
  "island.runner/v1": NoSlotProps;
  "island.dev/v1": NoSlotProps;
  "side-dock.action/v1": SideDockActionSlotMeta;
  "settings.category/v1": SettingsCategorySlotMeta;
  "settings.section/v1": SettingsSectionSlotMeta;
  "settings.runner/v1": NoSlotProps;
  "settings.layout/v1": SettingsLayoutMeta;
  "plugin-window.view/v1": PluginWindowViewSlotMeta;
}

export type SlotItemFor<Name extends keyof SlotPropsMap> = (Name extends keyof SlotMetaMap ? SlotMetaMap[Name] : Record<string, unknown>) & {
  id: string;
  order?: number;
  component: ComponentType<SlotPropsMap[Name]>;
  [meta: string]: unknown;
};

export interface DynamicSlotItemInput {
  id: string;
  order?: number;
  component?: ComponentType<any>;
  view?: Readonly<Record<string, unknown>>;
  [meta: string]: unknown;
}

export type SlotAcceptMode = "view" | "react";

export interface SlotRule {
  surface?: string | null;
  owner?: string;
  kind?: "single" | "list";
  max?: number;
  perPlugin?: number;
  groupBy?: string;
  accepts?: readonly SlotAcceptMode[];
  meta?: readonly string[] | Readonly<Record<string, unknown>>;
  props?: readonly string[];
  permission?: string | null;
  experimental?: boolean;
  builtinOnly?: boolean;
  keyByOwner?: boolean;
  protectedIds?: readonly string[];
}

export interface PublicSlotContribution {
  readonly id: string;
  readonly plugin: string;
  readonly order: number;
  readonly replaces: readonly string[];
  readonly meta: Readonly<Record<string, unknown>>;
}

export interface SlotBoundaryFailure {
  readonly slot: string;
  readonly id: string;
  readonly plugin: string;
  readonly error: unknown;
}

export interface DefinedSlotRenderOptions {
  group?: string;
  id?: string;
  props?: Readonly<Record<string, unknown>>;
  select?: (entries: readonly PublicSlotContribution[]) => readonly PublicSlotContribution[];
  fallback?: (error: unknown, entry: PublicSlotContribution) => unknown;
  onError?: (failure: SlotBoundaryFailure) => void;
}

export interface DefinedSlotHandle {
  readonly slot: string;
  readonly owner: string;
  readonly active: boolean;
  list(group?: string): readonly PublicSlotContribution[];
  onChange(listener: (entries: readonly PublicSlotContribution[]) => void): () => Promise<void>;
  render(options?: DefinedSlotRenderOptions): unknown[];
  readonly Slot: (props: DefinedSlotRenderOptions) => unknown;
  dispose(): Promise<void>;
}
