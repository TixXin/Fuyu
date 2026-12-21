/** Protocol identifier for every `fuyu-view/v1` document. */
export type ViewProtocolVersion = "fuyu-view/v1";

/** Unified semantic tones shared by command palette, tray, mobile, desktop cards and GPUI island surfaces. */
export type ViewTone = "neutral" | "accent" | "success" | "warning" | "danger" | "info";

/** Legacy tone inputs accepted by `normalizeTone`, including Command View's `"default"`. */
export type LegacyViewTone = ViewTone | "default";

/** Localized string or plain text shown inside a declarative view. */
export type ViewText = string | Readonly<Record<string, string>>;

/** Cross-surface icon descriptor: built-in icon name, remote/asset URL, or emoji. */
export type ViewIcon =
  | string
  | { readonly name: string }
  | { readonly url: string }
  | { readonly emoji: string };

/** Normalized form returned by `normalizeViewIcon`. */
export type NormalizedViewIcon =
  | { readonly name: string }
  | { readonly url: string }
  | { readonly emoji: string };

/** Safety tier used by remote surfaces such as the Fuyu mobile companion app. */
export type ViewSafetyLevel = "read" | "write" | "control";

/** JSON-compatible primitive or container carried across process boundaries. */
export type ViewJson =
  | null
  | boolean
  | number
  | string
  | readonly ViewJson[]
  | { readonly [key: string]: ViewJson };

/** Optional confirmation dialog shown before executing a destructive or sensitive action. */
export interface ViewActionConfirm {
  readonly title: ViewText;
  readonly message?: ViewText;
  readonly confirmLabel?: ViewText;
}

/** Unified dispatch target for a `ViewAction`. */
export type ViewActionDispatch =
  | { readonly kind: "command"; readonly command: string; readonly args?: ViewJson }
  | { readonly kind: "callback"; readonly action: string; readonly payload?: ViewJson }
  | { readonly kind: "copy"; readonly text: string }
  | { readonly kind: "openUrl"; readonly url: string }
  | { readonly kind: "intent"; readonly payloadType: string; readonly data: ViewJson };

export type ViewActionDispatchKind = ViewActionDispatch["kind"];

/** Unified action descriptor attached to documents, blocks, list items, grid cells or controls. */
export interface ViewAction {
  readonly id: string;
  readonly title: ViewText;
  readonly icon?: ViewIcon;
  readonly tone?: ViewTone;
  readonly primary?: boolean;
  readonly destructive?: boolean;
  readonly shortcut?: string;
  readonly confirm?: ViewActionConfirm;
  readonly safetyLevel?: ViewSafetyLevel;
  readonly dispatch: ViewActionDispatch;
}

/** Right-aligned badge or icon rendered beside a list row. */
export interface ViewAccessory {
  readonly text?: ViewText;
  readonly icon?: ViewIcon;
  readonly tooltip?: ViewText;
  readonly tone?: ViewTone;
}

/** Labelled fact or separator inside a detail pane. */
export type ViewMetadataEntry =
  | {
      readonly label: ViewText;
      readonly text?: ViewText;
      readonly icon?: ViewIcon;
      readonly link?: { readonly url: string; readonly text?: ViewText };
      readonly tags?: readonly { readonly text: ViewText; readonly tone?: ViewTone }[];
    }
  | { readonly separator: true };

/** Detail pane content attached to a list item or rendered standalone. */
export interface ViewDetailContent {
  readonly markdown?: string;
  readonly metadata?: readonly ViewMetadataEntry[];
}

export interface ViewSearchBar {
  readonly placeholder?: ViewText;
  readonly filtering?: "host" | "plugin";
  readonly throttle?: boolean;
}

export interface ViewEmptyState {
  readonly title: ViewText;
  readonly description?: ViewText;
  readonly icon?: ViewIcon;
}

export type ViewTrendDirection = "up" | "down" | "flat";

export interface ViewMetricTrend {
  readonly direction: ViewTrendDirection;
  readonly label?: ViewText;
  readonly tone?: ViewTone;
}

export type ViewMetricProgress =
  | number
  | {
      readonly value: number;
      readonly max?: number;
      readonly kind?: "bar" | "ring";
    };

/** Large status/KPI block (replaces legacy mobile/tray `status` cards). */
export interface MetricViewBlock {
  readonly type: "metric";
  readonly value: ViewText;
  readonly label: ViewText;
  readonly caption?: ViewText;
  readonly icon?: ViewIcon;
  readonly tone?: ViewTone;
  readonly trend?: ViewMetricTrend;
  readonly progress?: ViewMetricProgress;
  readonly staleAfterMs?: number;
  readonly actions?: readonly ViewAction[];
}

export interface ViewListItem {
  readonly id: string;
  readonly title: ViewText;
  readonly subtitle?: ViewText;
  readonly icon?: ViewIcon;
  readonly keywords?: readonly string[];
  readonly accessories?: readonly ViewAccessory[];
  readonly detail?: ViewDetailContent;
  readonly actions?: readonly ViewAction[];
}

export interface ViewSection<Item> {
  readonly id?: string;
  readonly title?: ViewText;
  readonly items: readonly Item[];
}

/** Structured list block supporting either grouped `sections` or flat `items`. */
export interface ListViewBlock {
  readonly type: "list";
  readonly searchBar?: ViewSearchBar;
  readonly isLoading?: boolean;
  readonly sections?: readonly ViewSection<ViewListItem>[];
  readonly items?: readonly ViewListItem[];
  readonly emptyView?: ViewEmptyState;
  readonly showDetail?: boolean;
  readonly actions?: readonly ViewAction[];
}

export type ViewGridColumns = 3 | 4 | 5 | 6;
export type ViewGridAspect = "1" | "3/2" | "2/3" | "4/3" | "16/9";

export interface ViewGridItem {
  readonly id: string;
  readonly title?: ViewText;
  readonly subtitle?: ViewText;
  readonly content: ViewIcon | { readonly color: string };
  readonly keywords?: readonly string[];
  readonly actions?: readonly ViewAction[];
}

/** Tile grid block for icons, media thumbnails, colour palettes or cards. */
export interface GridViewBlock {
  readonly type: "grid";
  readonly searchBar?: ViewSearchBar;
  readonly isLoading?: boolean;
  readonly columns?: ViewGridColumns;
  readonly aspect?: ViewGridAspect;
  readonly sections?: readonly ViewSection<ViewGridItem>[];
  readonly items?: readonly ViewGridItem[];
  readonly emptyView?: ViewEmptyState;
  readonly actions?: readonly ViewAction[];
}

/** Rich markdown and metadata block. */
export interface DetailViewBlock {
  readonly type: "detail";
  readonly isLoading?: boolean;
  readonly markdown: string;
  readonly metadata?: readonly ViewMetadataEntry[];
  readonly actions?: readonly ViewAction[];
}

export type ViewFormFieldType = "text" | "textarea" | "number" | "checkbox" | "select" | "date";

export interface ViewFormFieldOption {
  readonly value: string;
  readonly title: ViewText;
}

export interface ViewFormField {
  readonly id: string;
  readonly type: ViewFormFieldType;
  readonly title: ViewText;
  readonly placeholder?: ViewText;
  readonly info?: ViewText;
  readonly required?: boolean;
  readonly options?: readonly ViewFormFieldOption[];
}

/** Declarative form block; hosts manage text editing locally and submit final values. */
export interface FormViewBlock {
  readonly type: "form";
  readonly isLoading?: boolean;
  readonly fields: readonly ViewFormField[];
  readonly values?: Readonly<Record<string, ViewJson>>;
  readonly submitLabel?: ViewText;
  readonly submitAction?: string;
  readonly actions?: readonly ViewAction[];
}

export type ViewControlKind = "button" | "toggle" | "slider";

export interface ViewButtonControl {
  readonly kind: "button";
  readonly id: string;
  readonly label: ViewText;
  readonly icon?: ViewIcon;
  readonly tone?: ViewTone;
  readonly disabled?: boolean;
  readonly action: ViewAction;
}

export interface ViewToggleControl {
  readonly kind: "toggle";
  readonly id: string;
  readonly label: ViewText;
  readonly value: boolean;
  readonly disabled?: boolean;
  readonly action: ViewAction;
}

export interface ViewSliderControl {
  readonly kind: "slider";
  readonly id: string;
  readonly label: ViewText;
  readonly value: number;
  readonly min: number;
  readonly max: number;
  readonly step?: number;
  readonly disabled?: boolean;
  readonly action: ViewAction;
}

export type ViewControlItem = ViewButtonControl | ViewToggleControl | ViewSliderControl;

/** Interactive controls block (buttons, toggles and sliders). */
export interface ControlsViewBlock {
  readonly type: "controls";
  readonly items: readonly ViewControlItem[];
  readonly actions?: readonly ViewAction[];
}

export type ViewStackDirection = "vertical" | "horizontal";
export type ViewStackGap = number | "none" | "xs" | "sm" | "md" | "lg";

/** Lightweight container composing child blocks (maximum nesting depth 4). */
export interface StackViewBlock {
  readonly type: "stack";
  readonly direction: ViewStackDirection;
  readonly gap?: ViewStackGap;
  readonly children: readonly ViewBlock[];
}

/** Union of the 7 declarative view primitives in `fuyu-view/v1`. */
export type ViewBlock =
  | MetricViewBlock
  | ListViewBlock
  | GridViewBlock
  | DetailViewBlock
  | FormViewBlock
  | ControlsViewBlock
  | StackViewBlock;

export type ViewBlockType = ViewBlock["type"];

/** Single future frame in a declarative timeline (for surfaces such as `macos-widget`). */
export interface ViewTimelineEntry {
  readonly at: string | number;
  readonly title?: ViewText;
  readonly subtitle?: ViewText;
  readonly block: ViewBlock;
}

/** Top-level `fuyu-view/v1` document returned by a plugin or preview fixture. */
export interface ViewDocument {
  readonly protocol: ViewProtocolVersion;
  readonly id?: string;
  readonly title?: ViewText;
  readonly subtitle?: ViewText;
  readonly staleAfterMs?: number;
  readonly safetyLevel?: ViewSafetyLevel;
  readonly block: ViewBlock;
  readonly timeline?: readonly ViewTimelineEntry[];
  readonly actions?: readonly ViewAction[];
  readonly metadata?: readonly ViewMetadataEntry[];
}

export interface CreateViewDocumentOptions {
  readonly id?: string;
  readonly title?: ViewText;
  readonly subtitle?: ViewText;
  readonly staleAfterMs?: number;
  readonly safetyLevel?: ViewSafetyLevel;
  readonly timeline?: readonly ViewTimelineEntry[];
  readonly actions?: readonly ViewAction[];
  readonly metadata?: readonly ViewMetadataEntry[];
}

export declare const VIEW_PROTOCOL_VERSION: ViewProtocolVersion;
export declare const VIEW_TONES: readonly ViewTone[];
export declare const LEGACY_TONE_MAP: Readonly<Record<LegacyViewTone, ViewTone>>;
export declare const VIEW_BLOCK_TYPES: readonly ViewBlockType[];
export declare const VIEW_ACTION_DISPATCH_KINDS: readonly ViewActionDispatchKind[];
export declare const VIEW_CONTROL_KINDS: readonly ViewControlKind[];
export declare const VIEW_FORM_FIELD_TYPES: readonly ViewFormFieldType[];
export declare const VIEW_GRID_COLUMNS: readonly ViewGridColumns[];
export declare const VIEW_GRID_ASPECTS: readonly ViewGridAspect[];
export declare const VIEW_STACK_DIRECTIONS: readonly ViewStackDirection[];
export declare const VIEW_STACK_GAPS: readonly ("none" | "xs" | "sm" | "md" | "lg")[];
export declare const VIEW_TREND_DIRECTIONS: readonly ViewTrendDirection[];
export declare const VIEW_SAFETY_LEVELS: readonly ViewSafetyLevel[];
export declare const VIEW_RESERVED_SHORTCUTS: readonly string[];

export declare const VIEW_LIMITS: {
  readonly bytes: number;
  readonly maxDepth: number;
  readonly maxNodes: number;
  readonly sections: number;
  readonly items: number;
  readonly actions: number;
  readonly accessories: number;
  readonly metadata: number;
  readonly fields: number;
  readonly controls: number;
  readonly markdown: number;
  readonly textLength: number;
  readonly titleLength: number;
  readonly idLength: number;
  readonly urlLength: number;
  readonly staleMinMs: number;
  readonly staleMaxMs: number;
  readonly timelineEntries: number;
};

/** Returns true when `value` is a non-null, non-array plain object. */
export declare function isPlainObject(value: unknown): value is Record<string, unknown>;

/** Maps legacy tones (including Command View's `"default"`) into the unified `ViewTone` set. */
export declare function normalizeTone(tone: unknown, fallback?: ViewTone): ViewTone;

/** Picks the best string from a `ViewText` for `locale`, falling back to `zh-CN`, `en`, or `fallback`. */
export declare function resolveViewText(text: ViewText | null | undefined, locale?: string, fallback?: string): string;

/** Normalizes string, `{ name }`, `{ url }`, `{ emoji }` and legacy `{ image }` icon descriptors. */
export declare function normalizeViewIcon(icon: unknown): NormalizedViewIcon | null;

/** Checks whether a URL uses an allowed protocol (`https:`/`http:`, plus optional safe `data:image/*` or relative path). */
export declare function isSafeViewUrl(url: unknown, options?: { readonly allowDataImage?: boolean; readonly allowRelative?: boolean }): boolean;

/** Infers the mobile safety level (`read` / `write` / `control`) for an action. */
export declare function actionSafetyLevel(action: Partial<ViewAction> | null | undefined): ViewSafetyLevel;

/** Wraps a `ViewBlock` into a valid `fuyu-view/v1` `ViewDocument`. */
export declare function createViewDocument(block: ViewBlock, options?: CreateViewDocumentOptions): ViewDocument;

export declare function metricBlock(fields: Omit<MetricViewBlock, "type"> & { readonly tone?: LegacyViewTone }): MetricViewBlock;
export declare function listBlock(fields: Omit<ListViewBlock, "type">): ListViewBlock;
export declare function gridBlock(fields: Omit<GridViewBlock, "type">): GridViewBlock;
export declare function detailBlock(fields: Omit<DetailViewBlock, "type">): DetailViewBlock;
export declare function formBlock(fields: Omit<FormViewBlock, "type">): FormViewBlock;
export declare function controlsBlock(fields: Omit<ControlsViewBlock, "type">): ControlsViewBlock;
export declare function stackBlock(fields: Omit<StackViewBlock, "type" | "direction"> & { readonly direction?: ViewStackDirection }): StackViewBlock;
export declare function viewAction(fields: Omit<ViewAction, "tone"> & { readonly tone?: LegacyViewTone }): ViewAction;
