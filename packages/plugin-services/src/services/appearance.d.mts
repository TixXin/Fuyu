import type { ServiceDefinition } from "../define.mjs";

/** How the island draws its jellyfish: the smooth vector one, or one of the pixel looks. */
export type JellyfishStyle = "vector" | "flat" | "sticker" | "mono" | "neon" | "chunky" | "fine";

export declare const JELLYFISH_STYLES: readonly JellyfishStyle[];

export type Appearance = {
  jellyfishStyle: JellyfishStyle;
  /** When the island last reported its look, in ms since the epoch; `0` before it ever has. */
  at: number;
};

export type AppearanceMethods = {
  /** The island's current look. */
  get(): Appearance;
  /** Only Fuyu's own island window may call this; plugins get the error code `forbidden`. */
  report(params: { jellyfishStyle: JellyfishStyle }): Appearance;
};

export type AppearanceEvents = {
  /** Fired when the user picks another look. */
  changed: Appearance;
};

/** @since 0.3.17-beta.5 */
export declare const appearanceV1: ServiceDefinition<AppearanceMethods, AppearanceEvents, Record<never, never>>;
