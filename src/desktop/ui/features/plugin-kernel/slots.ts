import type { ComponentType } from "react";
import { BUILTIN, createSlots, SlotError, type SlotItem, type SlotRegistry } from "@fuyu/plugin-base/client/slots";
import type { SlotName } from "@fuyu/plugin-base/protocol";
import type { Translations } from "../../i18n";
import { builtinPlugins, cachedDisabledBuiltinIds, disabledBuiltinIds, subscribeBuiltinPlugins } from "./builtinSwitches.ts";
import { installIpcLedger, type IpcInternals } from "./ipcLedger.ts";
import { builtinRulesForWindow, slotSurfaceOf, windowForSurface, type SlotSurface, type SlotWindow } from "./slotPointsRegistry.ts";
import type { SlotTitle } from "./slotTitle.ts";

export type { SlotName, SlotSurface, SlotWindow };

export type SlotInput<Props extends object, Meta extends object> = Meta & {
  id: string;
  order?: number;
  component: ComponentType<Props>;
};

export type SlotEntry<Props extends object, Meta extends object> = SlotInput<Props, Meta> & {
  order: number;
  owner: string;
  seq: number;
  external: boolean;
  replaces: readonly string[];
  permissions?: readonly string[];
};

export interface SlotHandle<Props extends object, Meta extends object> {
  readonly name: string;
  readonly registry: SlotRegistry;
  add(item: SlotInput<Props, Meta>, owner?: string): () => void;
  items(group?: string): readonly SlotEntry<Props, Meta>[];
}

export type SlotIconProps = { size?: number | string; strokeWidth?: number | string; absoluteStrokeWidth?: boolean; className?: string };
export type SlotIcon = ComponentType<SlotIconProps>;
export type SlotWidth<Context = unknown> = number | ((context: Context) => number);

export interface IslandPageMeta<Features = unknown, Page extends string = string> {
  title?: SlotTitle;
  icon?: SlotIcon;
  shortcutOrder?: number;
  headerDot?: boolean;
  onDemand?: boolean;
  enabled?: (features: Features) => boolean;
  fallback?: (features: Features) => Page | null;
  fold?: IslandPageFold<Features, Page>;
}

export interface IslandPageFold<Features = unknown, Page extends string = string> {
  into: Page;
  when: (features: Features) => boolean;
  label: (t: Translations) => string;
}

export interface IslandHeaderMeta<Features = unknown> {
  enabled?: (features: Features) => boolean;
}

export interface IslandCollapsedMeta<Context = unknown> {
  group?: "gauges";
  width?: SlotWidth<Context>;
  hideable?: boolean;
  shown?: (context: Context) => boolean;
  opens?: string;
  label?: SlotTitle | ((t: Translations) => string);
}

export type IslandWidgetSize = "bar" | "s" | "m" | "l" | "w";
export type IslandWidgetPanelSize = Exclude<IslandWidgetSize, "bar">;

export interface IslandWidgetProps {
  size: IslandWidgetPanelSize;
  width: number;
  height: number;
  surface?: "island" | "desktop";
  visible?: boolean;
  reducedMotion?: boolean;
  powerMode?: "normal" | "saver";
}

export interface IslandWidgetMeta {
  sizes: readonly IslandWidgetSize[];
  label?: SlotTitle | ((t: Translations) => string);
  group?: string;
  icon?: SlotIcon;
}

export type DesktopWidgetSlotSize = "s" | "m" | "l" | "w" | "xl";
export type DesktopWidgetChrome = "card" | "glass" | "frameless";

export interface DesktopWidgetResizable {
  minWidth: number;
  minHeight: number;
  maxWidth?: number;
  maxHeight?: number;
  step?: number;
}

export type DesktopWidgetAnchor = "top-right" | "top-left" | "bottom-right" | "bottom-left" | "center";

export interface DesktopWidgetBoundsPatch {
  x?: number;
  y?: number;
  width?: number;
  height?: number;
}

export type DesktopWidgetBoundsReason = "locked" | "rate-limited" | "overlap-rejected" | "clamped" | "permission-undeclared";

export interface DesktopWidgetBoundsResult {
  applied: boolean;
  reason?: DesktopWidgetBoundsReason;
  rect: { x: number; y: number; width: number; height: number };
}

export interface DesktopWidgetSlotMeta {
  label?: SlotTitle | ((t: Translations) => string);
  description?: SlotTitle | ((t: Translations) => string);
  icon?: SlotIcon;
  sizes?: readonly DesktopWidgetSlotSize[];
  defaultSize?: DesktopWidgetSlotSize;
  defaultDimensions?: { width: number; height: number };
  defaultAnchor?: DesktopWidgetAnchor;
  resizable?: DesktopWidgetResizable;
  defaultChrome?: DesktopWidgetChrome;
  lockChrome?: boolean;
  allowCustomBackdrop?: boolean;
  multipleInstances?: boolean;
  configSchema?: Record<string, unknown>;
}

export interface DesktopWidgetSlotProps {
  instanceId: string;
  width: number;
  height: number;
  size: DesktopWidgetSlotSize;
  surface: "desktop";
  visible: boolean;
  reducedMotion: boolean;
  powerMode: "normal" | "saver";
  chrome: DesktopWidgetChrome;
  config: Record<string, unknown>;
  updateConfig: (patch: Record<string, unknown>) => void;
  x: number;
  y: number;
  locked: boolean;
  requestBounds: (patch: DesktopWidgetBoundsPatch) => DesktopWidgetBoundsResult;
}

export interface IslandCollapsedCenterMeta<Context = unknown> {
  width?: SlotWidth<Context>;
  shown?: (context: Context) => boolean;
}

export interface IslandAlertMeta<Sources = unknown> {
  trailing?: ComponentType<Sources>;
  popup: ComponentType<Sources>;
}

export interface IslandNoticeMeta<Sources = unknown> {
  active?: (sources: Sources) => boolean;
  actions: ComponentType<Sources>;
}

export interface SettingsCategoryMeta<Context = unknown, Group extends string = string, Category extends string = string> {
  group?: Group | null;
  icon?: SlotIcon;
  tabs?: readonly Category[];
  parent?: Category;
  tabOf?: Category;
  available?: (context: Context) => boolean;
  feature?: string;
  plugin?: string;
  aliases?: readonly string[];
}

export interface SettingsSectionMeta<Category extends string = string> {
  category: Category;
}

export interface PluginWindowViewMeta {
  windowId?: string;
  title?: string;
}

export type SideDockActionProps = SlotIconProps;

export interface SideDockActionMeta {
  label?: SlotTitle | ((t: Translations) => string);
  run: (context: { edge: "left" | "right" }) => void | Promise<void>;
}

const registries: Record<SlotWindow, SlotRegistry> = {
  island: createSlots(builtinRulesForWindow("island")),
  desktop: createSlots(builtinRulesForWindow("desktop")),
  settings: createSlots(builtinRulesForWindow("settings")),
  "plugin-window": createSlots(builtinRulesForWindow("plugin-window")),
  clipboard: createSlots(builtinRulesForWindow("clipboard")),
};

export function allWindowRegistries(): Readonly<Record<SlotWindow, SlotRegistry>> {
  return registries;
}

export function windowSlots(window: SlotWindow): SlotRegistry {
  return registries[window];
}

export function slotsBySurface(surface: SlotSurface, registry: SlotRegistry = windowSlots(windowForSurface(surface))): string[] {
  return registry.names(surface);
}

export function followBuiltinSwitches(registry: SlotRegistry): () => void {
  if (builtinPlugins() === null) {
    const cachedDisabled = cachedDisabledBuiltinIds();
    if (cachedDisabled.length > 0) registry.setDisabledOwners(cachedDisabled);
  }
  return subscribeBuiltinPlugins((plugins) => registry.setDisabledOwners(disabledBuiltinIds(plugins)));
}

function startDiagnostics() {
  const internals = (window as unknown as { __TAURI_INTERNALS__?: IpcInternals }).__TAURI_INTERNALS__;
  if (!internals || typeof internals.invoke !== "function") return;
  const ledger = installIpcLedger(internals);
  if (!ledger.recording) console.warn("Built-in plugin diagnostics cannot count commands and listeners here: invoke is read-only");
  void Promise.all([import("./diagnostics.ts"), import("./services.ts")])
    .then(([{ answerBuiltinDiagnostics }, { windowServices }]) => answerBuiltinDiagnostics(ledger, Object.values(registries), windowServices))
    .catch((error: unknown) => console.error("Could not start the built-in plugin diagnostics", error));
}

if (typeof window !== "undefined") {
  for (const registry of Object.values(registries)) followBuiltinSwitches(registry);
  // eslint-disable-next-line no-restricted-syntax
  if (import.meta.env && import.meta.env.DEV) {
    try {
      startDiagnostics();
    } catch (error) {
      console.error("Could not start the built-in plugin diagnostics", error);
    }
  }
}

export function slotWindowOf(name: string): SlotWindow {
  return windowForSurface(slotSurfaceOf(name));
}

type PlaceholderTagged = {
  fuyuLazyPlaceholder?: boolean;
};

export function markLazySlotPlaceholder<T extends object | ((...args: never[]) => unknown)>(component: T): T {
  (component as unknown as PlaceholderTagged).fuyuLazyPlaceholder = true;
  return component;
}

export function isLazySlotPlaceholder(component: unknown): boolean {
  return (
    (typeof component === "function" || (typeof component === "object" && component !== null)) &&
    (component as PlaceholderTagged).fuyuLazyPlaceholder === true
  );
}

const realSlotCounts = new WeakMap<SlotRegistry, Map<string, number>>();

function realCountsFor(registry: SlotRegistry): Map<string, number> {
  let counts = realSlotCounts.get(registry);
  if (!counts) {
    counts = new Map<string, number>();
    realSlotCounts.set(registry, counts);
  }
  return counts;
}

function hasRegisteredRealSlotItem(registry: SlotRegistry, name: string, id: string): boolean {
  if ((realCountsFor(registry).get(`${name}\0${id}`) ?? 0) > 0) return true;
  return registry.items(name).some((entry) => entry.id === id && !isLazySlotPlaceholder(entry.component));
}

export function defineDynamicSlot<Props extends object, Meta extends object = Record<never, never>>(
  name: string,
  registry: SlotRegistry = windowSlots(slotWindowOf(name)),
): SlotHandle<Props, Meta> {
  return {
    name,
    registry,
    add: (item, owner = BUILTIN) => {
      if (isLazySlotPlaceholder(item.component)) {
        if (hasRegisteredRealSlotItem(registry, name, item.id)) return () => undefined;
        return registry.add(name, item, owner, { external: false });
      }
      const counts = realCountsFor(registry);
      const key = `${name}\0${item.id}`;
      const off = registry.add(name, item, owner, { external: false });
      counts.set(key, (counts.get(key) ?? 0) + 1);
      let active = true;
      return () => {
        if (!active) return;
        active = false;
        const left = (counts.get(key) ?? 1) - 1;
        if (left <= 0) counts.delete(key);
        else counts.set(key, left);
        off();
      };
    },
    items: (group) => registry.items(name, group) as SlotItem[] as unknown as SlotEntry<Props, Meta>[],
  };
}

export function defineSlot<Props extends object, Meta extends object = Record<never, never>>(
  name: SlotName,
  registry: SlotRegistry = windowSlots(slotWindowOf(name)),
): SlotHandle<Props, Meta> {
  if (!registry.names().includes(name)) throw new SlotError("no-slot", `there is no slot ${name}`);
  return defineDynamicSlot<Props, Meta>(name, registry);
}

export interface SlotFailure {
  slot: string;
  id: string;
  owner: string;
  external: boolean;
  error: unknown;
}

export function reportSlotError({ slot, id, owner, external, error }: SlotFailure) {
  console.error(`[slot ${slot}] ${external ? "plugin" : "built-in"} item ${id} from ${owner} failed and was taken out`, error);
}
