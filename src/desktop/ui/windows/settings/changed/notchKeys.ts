import { DEFAULT_NOTCH_RIM_SETTINGS } from "../../../lib/settings/notchRimSettings.ts";
import { DEFAULT_NOTCH_RING_SETTINGS } from "../../../lib/settings/notchRingSettings.ts";

const others = <T extends object>(defaults: T, first: keyof T) => (Object.keys(defaults) as (keyof T)[]).filter((key) => key !== first);

export const NOTCH_RIM_SETTING_KEYS = others(DEFAULT_NOTCH_RIM_SETTINGS, "notchRimIslandStyle");
export const NOTCH_RING_SETTING_KEYS = others(DEFAULT_NOTCH_RING_SETTINGS, "notchRingIslandStyle");
