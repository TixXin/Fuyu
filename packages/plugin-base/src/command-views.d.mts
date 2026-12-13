import type { SemanticPayloadType } from "@fuyu/plugin-manifest";
import type { SearchSourceIcon } from "./index.mjs";
import type { Json } from "./services.mjs";

/** Semantic payload attached to a view item or passed in `CommandActionResult.handoff`. */
export interface ViewPayload {
  type: SemanticPayloadType;
  text?: string;
  url?: string;
  path?: string;
  paths?: string[];
  mime?: string;
  data?: Json;
  meta?: Json;
}

/** Text shown in a view: one string, or one per language (`{ "zh-CN": "…", en: "…" }`). */
export type ViewText = string | { readonly "zh-CN"?: string; readonly en?: string };

/** A status colour; the island draws it with the theme's status tokens. */
export type ViewTone = "default" | "success" | "warning" | "danger" | "info";

/** A built-in icon name, `emoji:…`, `text:…`, or an image: a path inside the plugin package or a `data:image/…` URL. */
export type ViewIcon = SearchSourceIcon | { readonly image: string };

/**
 * One entry in an action panel (`Ctrl/⌘+K`). `copy` and `openUrl` are done by Fuyu itself and never reach the
 * plugin; any other action goes to `ctx.commands.onAction`. Enter runs the `primary` action, or the first one.
 */
export interface ViewAction {
  id: string;
  title: ViewText;
  icon?: ViewIcon;
  /** Like `"mod+c"` or `"mod+shift+enter"`; one that clashes with Fuyu's own keys is ignored. */
  shortcut?: string;
  primary?: boolean;
  style?: "default" | "destructive";
  /** Ask before running the action. */
  confirm?: { title: ViewText; message?: ViewText };
  copy?: string;
  /** An `http:` or `https:` link, opened in the system browser. */
  openUrl?: string;
}

/** Small text or an icon at the right of a list row; at most 3 per row. */
export interface ViewAccessory {
  text?: ViewText;
  icon?: ViewIcon;
  tooltip?: ViewText;
  tone?: ViewTone;
}

export type ViewMetadataEntry =
  | {
      label: ViewText;
      text?: ViewText;
      icon?: ViewIcon;
      link?: { url: string; text?: ViewText };
      tags?: { text: ViewText; tone?: ViewTone }[];
    }
  | { separator: true };

/** Markdown (no HTML; links open in the system browser) and labelled facts, shown beside a list or as a whole view. */
export interface ViewDetailContent {
  markdown?: string;
  metadata?: ViewMetadataEntry[];
}

export interface ViewSearchBar {
  placeholder?: ViewText;
  /** `"host"` (default): Fuyu filters by title, subtitle and keywords. `"plugin"`: every change asks the provider again. */
  filtering?: "host" | "plugin";
  /** With `filtering: "plugin"`, wait 300 ms after typing stops. */
  throttle?: boolean;
}

export interface ViewEmpty {
  title: ViewText;
  description?: ViewText;
  icon?: ViewIcon;
}

export interface ViewListItem {
  id: string;
  title: ViewText;
  subtitle?: ViewText;
  icon?: ViewIcon;
  keywords?: string[];
  accessories?: ViewAccessory[];
  actions?: ViewAction[];
  /** Shown at the right when the view sets `showDetail` and this row is selected. */
  detail?: ViewDetailContent;
  /** Optional semantic payload exposed to the "Send to…" action menu (`intents/v1`). */
  payload?: ViewPayload;
}

export interface ViewSection<Item> {
  id?: string;
  title?: ViewText;
  items: Item[];
}

export interface ListView {
  type: "list";
  navigationTitle?: ViewText;
  searchBar?: ViewSearchBar;
  isLoading?: boolean;
  sections: ViewSection<ViewListItem>[];
  emptyView?: ViewEmpty;
  showDetail?: boolean;
}

export interface ViewGridItem {
  id: string;
  title?: ViewText;
  subtitle?: ViewText;
  content: ViewIcon | { readonly color: string };
  keywords?: string[];
  actions?: ViewAction[];
  /** Optional semantic payload exposed to the "Send to…" action menu (`intents/v1`). */
  payload?: ViewPayload;
}

export interface GridView {
  type: "grid";
  navigationTitle?: ViewText;
  searchBar?: ViewSearchBar;
  isLoading?: boolean;
  /** Default 5. */
  columns?: 3 | 4 | 5 | 6;
  /** Width / height of a cell; default square. */
  aspect?: "1" | "3/2" | "2/3" | "4/3" | "16/9";
  sections: ViewSection<ViewGridItem>[];
  emptyView?: ViewEmpty;
}

export interface DetailView {
  type: "detail";
  navigationTitle?: ViewText;
  isLoading?: boolean;
  markdown: string;
  metadata?: ViewMetadataEntry[];
  actions?: ViewAction[];
  /** Optional semantic payload exposed to the "Send to…" action menu (`intents/v1`). */
  payload?: ViewPayload;
}

export type ViewFormFieldType = "text" | "textarea" | "number" | "checkbox" | "select" | "date";

export interface ViewFormField {
  id: string;
  type: ViewFormFieldType;
  title: ViewText;
  placeholder?: ViewText;
  /** A hint under the field. */
  info?: ViewText;
  required?: boolean;
  /** Required for `select`. */
  options?: { value: string; title: ViewText }[];
}

export interface FormView {
  type: "form";
  navigationTitle?: ViewText;
  isLoading?: boolean;
  fields: ViewFormField[];
  /** Starting values by field id. */
  values?: Record<string, Json>;
  /** The submit button (also `mod+enter`); Fuyu checks `required` fields first, then sends `action` (default `"submit"`) with every value. */
  submit: { title: ViewText; action?: string };
  actions?: ViewAction[];
}

/** What a view command shows: see docs/architecture/plugins/command-views.md. */
export type CommandView = ListView | GridView | DetailView | FormView;

export type CommandViewType = CommandView["type"];

/**
 * A change to the view on screen. Fields of the same view type are merged in; `appendMarkdown` adds to the end of a
 * detail view's `markdown`; `replace` swaps the whole view.
 */
export type CommandViewPatch =
  | (Partial<Omit<ListView, "type">> & { type?: "list" })
  | (Partial<Omit<GridView, "type">> & { type?: "grid" })
  | (Partial<Omit<DetailView, "type">> & { type?: "detail"; appendMarkdown?: string })
  | (Partial<Omit<FormView, "type">> & { type?: "form" })
  | { replace: CommandView };

/** What `ctx.commands.view` providers receive. */
export interface CommandViewRequest {
  command: string;
  viewId: string;
  /** What is in the search bar. */
  query: string;
  /** From `push: { command, args }`, or `{ query }` for a fallback command. */
  args?: Json;
  locale: "zh-CN" | "en";
  /** Aborted when the user leaves this view or a newer query replaces this one. */
  signal: { readonly aborted: boolean; addEventListener(type: "abort", listener: () => void): void };
}

export interface CommandActionEvent {
  command: string;
  viewId: string;
  action: string;
  /** The selected row or cell, or `null` for an action of the view itself. */
  item: { id: string; section: string | null } | null;
  /** A form's values by field id; `{}` for other views. */
  values: Record<string, Json>;
  query: string;
}

/**
 * What an action handler can return; every field is optional and they run in this order. `push` opens another
 * `view` command of this plugin (or another enabled plugin when `plugin` is set), or a view given inline (8 levels at most);
 * `handoff` dispatches a semantic payload to another plugin via `intents/v1`; `pop` goes back one level, or `n`.
 */
export interface CommandActionResult {
  /** With `{ view }`, `viewId` is filled in by Fuyu when it passes the result to the island; plugins leave it out. Set `plugin` to push another plugin's `mode: "view"` command. */
  push?: { plugin?: string; command: string; args?: Json } | { view: CommandView; viewId?: string };
  /** Hand off a semantic payload to another compatible plugin (`target` runs immediately; omit `target` to open the "Send to…" picker). */
  handoff?: { payload: ViewPayload; target?: { plugin: string; command: string } };
  pop?: true | number;
  replace?: CommandView;
  copy?: string;
  /** A built-in island page, or one this plugin registered in `island.page/v1`. */
  page?: string;
  message?: ViewText;
  close?: boolean;
}

export type CommandViewErrorCode = "not-found" | "not-view" | "bad-view" | "too-deep" | "timeout" | "failed";

export declare const COMMAND_VIEW_TYPES: readonly CommandViewType[];
export declare const VIEW_TONES: readonly ViewTone[];
export declare const VIEW_FORM_FIELD_TYPES: readonly ViewFormFieldType[];
export declare const VIEW_GRID_COLUMNS: readonly (3 | 4 | 5 | 6)[];
export declare const VIEW_GRID_ASPECTS: readonly ("1" | "3/2" | "2/3" | "4/3" | "16/9")[];
export declare const VIEW_RESERVED_SHORTCUTS: readonly string[];
export declare const COMMAND_VIEW_ERRORS: readonly CommandViewErrorCode[];
export declare const COMMAND_VIEW_LIMITS: {
  readonly bytes: number;
  readonly sections: number;
  readonly items: number;
  readonly actions: number;
  readonly accessories: number;
  readonly metadata: number;
  readonly fields: number;
  readonly markdown: number;
  readonly depth: number;
  readonly viewTimeoutMs: number;
  readonly actionTimeoutMs: number;
  readonly searchThrottleMs: number;
};
