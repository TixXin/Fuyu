import type { ExtensionPointSchema } from "./extensions.mjs";
import type { LocalizedText, PluginPermission } from "./manifest.mjs";

export type SlotPointSurface = "island" | "desktop" | "settings" | "plugin-window" | "side-dock" | "clipboard";
export type SlotPointKind = "list" | "single";
export type SlotPointAcceptMode = "view" | "react";

export interface PluginSlotPoint {
  surface: SlotPointSurface;
  kind?: SlotPointKind;
  perPlugin?: number;
  max?: number;
  groupBy?: string;
  accepts?: SlotPointAcceptMode[];
  meta?: ExtensionPointSchema;
  props?: string[];
  permission?: PluginPermission | null;
  description?: string | LocalizedText;
}

export interface NormalizedPluginSlotPoint {
  surface: SlotPointSurface;
  kind: SlotPointKind;
  perPlugin: number;
  max?: number;
  groupBy?: string;
  accepts: SlotPointAcceptMode[];
  meta?: ExtensionPointSchema;
  props: string[];
  permission: string | null;
  description?: string | LocalizedText;
}

export declare const MAX_SLOT_POINTS: number;
export declare const MAX_SLOT_POINT_PROPS: number;
export declare const MAX_SLOT_POINT_PER_PLUGIN: number;
export declare const SLOT_POINT_SURFACES: readonly SlotPointSurface[];
export declare const SLOT_POINT_KINDS: readonly SlotPointKind[];
export declare const SLOT_POINT_ACCEPTS: readonly SlotPointAcceptMode[];
export declare const SLOT_PROP_NAME: RegExp;
export { BUILTIN_SLOT_NAMES, canDeclareSlotPoint, LEGACY_SLOT_OWNERS } from "./names.mjs";

export declare function isAllowedSlotPropName(name: unknown): name is string;
export declare function slotPointsOf(app: unknown): Record<string, NormalizedPluginSlotPoint>;
