import type { ServiceDefinition } from "../define.mjs";
import type { MobileSurfaceLevel } from "../generated/rust.mjs";

export type MobileCardKind = "status" | "list" | "controls";

export type MobileCardTone = "neutral" | "accent" | "success" | "warning" | "danger";

export type SurfaceCardBase = {
  /** Phones grey the card out when it is older than this (10 seconds to 24 hours, default 10 minutes). */
  staleAfterMs?: number;
};

export type MobileStatusCard = SurfaceCardBase & {
  kind: "status";
  title?: string;
  value: string;
  caption?: string;
  icon?: string;
  tone?: MobileCardTone;
};

export type MobileListCard = SurfaceCardBase & {
  kind: "list";
  title?: string;
  items: { id: string; title: string; caption?: string; icon?: string; action?: { method: string; label: string } }[];
};

export type MobileControl =
  | { kind: "button"; id: string; label: string; method: string }
  | { kind: "toggle"; id: string; label: string; method: string; value: boolean }
  | { kind: "slider"; id: string; label: string; method: string; value: number; min: number; max: number; step?: number };

export type MobileControlsCard = SurfaceCardBase & {
  kind: "controls";
  title?: string;
  controls: MobileControl[];
};

/** What the phone draws for a surface. Plain data only: the phone never runs plugin code or loads plugin pages. */
export type MobileCard = MobileStatusCard | MobileListCard | MobileControlsCard;

export type SurfaceCardKind = MobileCardKind;
export type SurfaceCardTone = MobileCardTone;
export type SurfaceStatusCard = MobileStatusCard;
export type SurfaceListCard = MobileListCard;
export type SurfaceControl = MobileControl;
export type SurfaceControlsCard = MobileControlsCard;
/** The card vocabulary shared by every surface that draws plugin cards (phone, tray). Fields are only ever added, never changed. */
export type SurfaceCard = MobileCard;

export type MobileSurfaceCall = {
  /** Answer with `respond({ id, ... })` within 15 seconds. */
  id: string;
  surface: string;
  method: string;
  level: MobileSurfaceLevel;
  params: unknown;
  device: string;
};

export type FuyuMobileMethods = {
  /** `surface` must be declared under `fuyu.mobile.surfaces` in this plugin's package.json. Registering again replaces the card. */
  register(params: { surface: string; card?: MobileCard }): { registered: true };
  unregister(params: { surface: string }): { removed: boolean };
  respond(params: { id: string; result?: unknown; error?: { code?: string; message: string } }): { ok: true };
  /** Tells phones that have the surface open that its data changed; `event` must be declared for that surface. */
  publish(params: { surface: string; event: string; data?: unknown }): { delivered: number };
};

export type FuyuMobileEvents = {
  /** Sent only to the plugin that registered `surface`, after the gateway checked the method against the manifest and the user's grant. */
  call: MobileSurfaceCall;
};

export declare const MOBILE_CARD_KINDS: readonly MobileCardKind[];

/**
 * Put a plugin on the phone. Declare the surfaces in `fuyu.mobile.surfaces`, `register` each one from the host part,
 * and answer `call` events with `respond`. The user decides on the computer what each level may do.
 * Provided by `@fuyu/mobile-bridge`.
 * @since 0.3.17-beta.6
 */
export const fuyuMobileV1: ServiceDefinition<FuyuMobileMethods, FuyuMobileEvents, {}>;
