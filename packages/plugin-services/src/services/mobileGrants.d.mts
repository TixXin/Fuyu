import type { ServiceDefinition } from "../define.mjs";
import type { MobileSurfaceAuditEntry, MobileSurfaceAuditOutcome, MobileSurfaceGrant, MobileSurfaceLevel, MobileSurfaceRateBucket } from "../generated/rust.mjs";

export type { MobileSurfaceAuditEntry, MobileSurfaceAuditOutcome, MobileSurfaceGrant, MobileSurfaceLevel, MobileSurfaceRateBucket } from "../generated/rust.mjs";

/** One panel a plugin declares under `fuyu.mobile.surfaces` in its package.json: the most it may ever offer the phone. */
export type MobileSurfaceDeclaration = {
  /** 1-32 lowercase letters, digits or `-`, starting with a letter; unique within the plugin. */
  id: string;
  /** The highest level any of its methods needs. Each method's own level is the surface level. */
  level: MobileSurfaceLevel;
  /** Empty for a surface drawn from a view command (`view`); the gateway offers `refresh`, `run` and `runDanger` itself. */
  methods: string[];
  events?: string[];
  /** A `mode: "view"` command of the same plugin whose `list` view is shown on the phone as a list card. */
  view?: string;
  /** For `view` surfaces: when the phone greys the card out (10 seconds to 24 hours, default 10 minutes). */
  staleAfterMs?: number;
};

export type MobileDeclaredPlugin = {
  plugin: string;
  displayName: { "zh-CN"?: string; en?: string } | null;
  surfaces: MobileSurfaceDeclaration[];
};

export type MobileCallSite = {
  plugin: string;
  /** The paired phone's name, as the gateway knows it. */
  device: string;
  /** The paired phone's immutable device id, used for rate limiting and audit attribution when present. */
  deviceId?: string;
  level: MobileSurfaceLevel;
  method: string;
};

export type MobileGrantsMethods = {
  /** Installed plugins (not ones installed by hand) that declare `fuyu.mobile`. */
  surfaces(): { plugins: MobileDeclaredPlugin[] };
  /** Built-in surfaces (`builtin:<name>`) and every plugin the user has decided on, with what each level allows now. */
  grants(): { grants: MobileSurfaceGrant[] };
  /** The latest 100 write and control calls from phones, newest first. Never holds clipboard text. */
  audit(): { entries: MobileSurfaceAuditEntry[] };
  /** Fails with `permission-denied` or `rate-limited`. A control call shows a notice on the island. */
  authorize(params: MobileCallSite & { bucket?: MobileSurfaceRateBucket }): { allowed: true };
  record(params: MobileCallSite & { outcome: MobileSurfaceAuditOutcome }): { allowed: true };
  /** Turns a level off. Nothing can turn a level on except the settings window. */
  revoke(params: { plugin: string; level: MobileSurfaceLevel }): { grants: MobileSurfaceGrant[] };
};

export type MobileGrantsEvents = {
  changed: { grants: MobileSurfaceGrant[] };
};

export declare const MOBILE_SURFACE_LEVELS: readonly MobileSurfaceLevel[];
export declare const MOBILE_GATEWAY_PLUGIN: "@fuyu/mobile-bridge";

/**
 * The phone gateway's gate: only `@fuyu/mobile-bridge` may call `authorize`, `record` and `revoke`; Fuyu's own windows
 * may also read. Grants live in `<fuyuHome>/mobile-surface-grants.json`; see docs/architecture/plugins/mobile-surface.md.
 * @since 0.3.17-beta.6
 */
export const mobileGrantsV1: ServiceDefinition<MobileGrantsMethods, MobileGrantsEvents, {}>;
