export { SERVICE_NAME } from "@fuyu/plugin-manifest/names";
export type LocaleId = "zh-CN" | "en";
export type LocalizedText = string | Readonly<Record<string, string>>;
export declare const DEFAULT_LOCALE: "zh-CN";
export function normalizeLocale(value: unknown): LocaleId;
export function pickLocale(map: unknown, locale?: string): string;
export declare const HOST_PROTOCOL: 2;
export declare const WINDOW_PROTOCOL: 1;
export declare const CLOSE: {
  readonly stopping: 4000;
  readonly badToken: 4401;
  readonly badOrigin: 4403;
  readonly noHello: 4408;
  readonly badProtocol: 4426;
};
export declare const SERVICE_CALLS: readonly ["service.call", "service.on", "service.off"];
export type ServiceCallName = (typeof SERVICE_CALLS)[number];
export declare const SERVICE_TIMEOUT_MS: 30000;
export declare const WINDOW_ORIGINS: readonly string[];
export declare const SLOT_THEME: readonly string[];
export declare const SHARED_MODULES: {
  readonly react: "__shared/react.js";
  readonly "react/jsx-runtime": "__shared/react-jsx-runtime.js";
  readonly "fuyu-plugin/ui": "__shared/ui.js";
};
export declare const HOST_SHARED_MODULES: readonly ["@fuyu/plugin-base", "fuyu-plugin", "@fuyu/plugin-base/services"];
export interface SlotDefinition {
  readonly kind: "list" | "single";
  readonly max?: number;
  readonly perPlugin: number;
  readonly groupBy?: string;
  readonly meta: readonly string[];
  readonly experimental?: boolean;
  readonly builtinOnly?: boolean;
}
export type SlotName =
  | "island.page/v1"
  | "island.header/v1"
  | "island.collapsed/v1"
  | "island.collapsed-center/v1"
  | "island.widget/v1"
  | "island.alert/v1"
  | "island.notice/v1"
  | "island.line/v1"
  | "island.side/v1"
  | "island.overlay/v1"
  | "island.runner/v1"
  | "island.dev/v1"
  | "side-dock.action/v1"
  | "settings.category/v1"
  | "settings.section/v1"
  | "settings.runner/v1"
  | "plugin-window.view/v1";
export declare const SLOTS: { readonly [Name in SlotName]: SlotDefinition };
export declare const EXPERIMENTAL_SERVICES: readonly string[];
/** Shared modules that are experimental, with the name a plugin lists in `fuyu.experimental` to import them. */
export declare const EXPERIMENTAL_MODULES: Readonly<Record<string, string>>;
/** What a plugin may name in `inject` besides a versioned service: members the plugin host adds to `ctx`. */
export declare const CTX_MEMBERS: readonly string[];
/** Extension points the app's built-in plugins provide (`ctx.inject(["search.sources"], ...)`). */
export declare const EXTENSION_POINTS: readonly string[];
/** `CTX_MEMBERS` and `EXTENSION_POINTS` together: every name `inject` accepts that is not a service name. */
export declare const INJECTABLE: readonly string[];
export declare const PEER_ORIGIN: string;
export declare const PEER_WINDOW: string;
