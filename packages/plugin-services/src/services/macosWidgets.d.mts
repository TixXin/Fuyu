import type { Json } from "@fuyu/plugin-base/services";
import type { ServiceDefinition } from "../define.mjs";

export type MacosWidgetSetViewParams = {
  cardId?: string;
  title?: string | Record<string, string>;
  subtitle?: string | Record<string, string>;
  view: Record<string, Json>;
};

export type MacosWidgetSetViewResult = {
  accepted: boolean;
  supported?: boolean;
  cardKey?: string;
  reloaded?: boolean;
  coalesced?: boolean;
};

export type MacosWidgetRemoveViewParams = {
  cardId?: string;
};

export type MacosWidgetRemoveViewResult = {
  removed: boolean;
};

export type MacosWidgetsMethods = {
  setView(params: MacosWidgetSetViewParams): MacosWidgetSetViewResult;
  removeView(params?: MacosWidgetRemoveViewParams): MacosWidgetRemoveViewResult;
  clear(): { cleared: boolean };
};

export declare const MACOS_WIDGET_DEFAULT_CARD_ID: "default";

/** Native macOS WidgetKit snapshot bridge for `fuyu-view/v1` cards. @since 0.3.19-beta.6 */
export declare const macosWidgetsV1: ServiceDefinition<MacosWidgetsMethods, {}, {}>;
