import type {
  ViewAction,
  ViewActionDispatchKind,
  ViewBlockType,
  ViewControlKind,
  ViewDocument,
} from "./protocol.mjs";

/** Standard target renderer surfaces supported by `fuyu-view/v1`. */
export type ViewSurfaceId = "command-palette" | "tray" | "mobile" | "island-gpui" | "desktop-card" | "macos-widget";

export type MacosWidgetSize = "small" | "medium" | "large";
export type MacosWidgetSizeAlias = MacosWidgetSize | "s" | "m" | "l";

/** Capability profile declared by each renderer surface. */
export interface SurfaceCapabilities {
  readonly id: string;
  readonly blocks: readonly ViewBlockType[];
  readonly maxListItems: number;
  readonly listLimits?: Readonly<Record<MacosWidgetSize, number>>;
  readonly maxSections: number;
  readonly maxControls: number;
  readonly maxActionsPerItem: number;
  readonly maxStackDepth: number;
  readonly controlKinds: readonly ViewControlKind[];
  readonly dispatchKinds: readonly ViewActionDispatchKind[];
  readonly supportsConfirm: boolean;
  readonly supportsShortcut: boolean;
  readonly supportsSearchBar: boolean;
  readonly supportsDetailPane: boolean;
  readonly supportsMarkdown: boolean;
  readonly supportsStaleAfterMs: boolean;
  readonly supportsSafetyLevels: boolean;
  readonly supportsRichIcons: boolean;
  readonly supportsTimeline?: boolean;
}

/** Explicit, transparent warning emitted whenever a view is trimmed or downgraded for a target surface. */
export interface ViewAdaptWarning {
  readonly path: string;
  readonly code: string;
  readonly message: string;
  readonly surface: string;
}

export interface AdaptViewOptions {
  /** Locale used when synthesizing summary card captions during downgrade. */
  readonly locale?: string;
  /** Optional fallback action attached to downgraded summary cards when the original block had no actions. */
  readonly fallbackAction?: ViewAction;
  /** Target widget family size when adapting for `macos-widget` (`small`: 3, `medium`: 4, `large`: 10 list items). */
  readonly size?: MacosWidgetSizeAlias;
}

export interface AdaptViewResult {
  readonly surface: string;
  readonly capabilities: SurfaceCapabilities;
  readonly view: ViewDocument;
  readonly warnings: readonly ViewAdaptWarning[];
  readonly downgraded: boolean;
}

export declare const VIEW_SURFACES: readonly ViewSurfaceId[];
export declare const MACOS_WIDGET_SIZES: readonly MacosWidgetSize[];
export declare const MACOS_WIDGET_LIST_LIMITS: Readonly<Record<MacosWidgetSizeAlias, number>>;
export declare const SURFACE_CAPABILITIES: Readonly<Record<ViewSurfaceId, SurfaceCapabilities>>;

/** Resolves the maximum list item count for a `macos-widget` size (`3` / `4` / `10`). */
export declare function resolveMacosWidgetListLimit(size?: MacosWidgetSizeAlias): number;

/** Resolves a built-in surface id or validates a custom capability profile. */
export declare function getSurfaceCapabilities(surface: ViewSurfaceId | SurfaceCapabilities): SurfaceCapabilities;

/**
 * Adapts a `fuyu-view/v1` document to a target surface's capability profile using unambiguous downgrade rules.
 * Every omission, truncation or block downgrade is recorded in `warnings` and sets `downgraded: true`.
 */
export declare function adaptViewForSurface(
  doc: ViewDocument,
  surface: ViewSurfaceId | SurfaceCapabilities,
  opts?: AdaptViewOptions,
): AdaptViewResult;
