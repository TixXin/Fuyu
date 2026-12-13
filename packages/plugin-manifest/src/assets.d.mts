import type { LocalizedText } from "./manifest.mjs";

export type AssetText = string | LocalizedText;

export type MascotKind = "pixel" | "vector";

export type SoundEventName =
  | "start"
  | "complete"
  | "error"
  | "approval"
  | "question"
  | "ack"
  | "compact"
  | "idle"
  | "quotaLow"
  | "quotaReset"
  | "notify"
  | "warning";

export interface PluginThemeAsset {
  /** Stable identifier unique within the plugin (1-64 lowercase letters, digits, `.` or `-`). */
  id: string;
  /** Display name as plain text or localized `{ "zh-CN", "en" }`. */
  name: AssetText;
  /** Optional short description as plain text or localized text. */
  description?: AssetText;
  /** Relative path to a JSON theme file inside the package (reusing `ThemeFile` format). */
  file: string;
}

export interface PluginMascotAsset {
  /** Stable identifier unique within the plugin (1-64 lowercase letters, digits, `.` or `-`). */
  id: string;
  /** Display name as plain text or localized `{ "zh-CN", "en" }`. */
  name: AssetText;
  /** `"pixel"` points to a `pet.json` manifest (and optional `.webp`/`.png` sheet); `"vector"` points to an `.svg` asset. */
  kind: MascotKind;
  /** Relative path inside the package (`.json` for pixel mascots, `.svg` for vector mascots). */
  file: string;
  /** Optional relative path to a `.webp` or `.png` spritesheet for `"pixel"` mascots. */
  sheet?: string;
}

export interface PluginSoundPackAsset {
  /** Stable identifier unique within the plugin (1-64 lowercase letters, digits, `.` or `-`). */
  id: string;
  /** Display name as plain text or localized `{ "zh-CN", "en" }`. */
  name: AssetText;
  /** Optional short description as plain text or localized text. */
  description?: AssetText;
  /** Relative directory inside the package holding the audio files. */
  dir: string;
  /** Semantic sound event names mapped to relative audio files (`.wav`, `.mp3`, `.ogg`, `.m4a`) under `dir`. */
  events: Partial<Record<SoundEventName, string>>;
}

export declare const MAX_THEMES: number;
export declare const MAX_MASCOTS: number;
export declare const MAX_SOUND_PACKS: number;
export declare const ASSET_ID: RegExp;
export declare const MASCOT_KINDS: readonly MascotKind[];
export declare const THEME_EXTENSIONS: readonly [".json"];
export declare const MASCOT_PIXEL_FILE_EXTENSIONS: readonly [".json"];
export declare const MASCOT_PIXEL_SHEET_EXTENSIONS: readonly [".webp", ".png"];
export declare const MASCOT_VECTOR_FILE_EXTENSIONS: readonly [".svg"];
export declare const SOUND_EXTENSIONS: readonly [".wav", ".mp3", ".ogg", ".m4a"];
export declare const SOUND_EVENT_NAMES: readonly SoundEventName[];
export declare const MAX_THEME_ASSET_BYTES: number;
export declare const MAX_MASCOT_MANIFEST_BYTES: number;
export declare const MAX_MASCOT_SHEET_BYTES: number;
export declare const MAX_MASCOT_VECTOR_BYTES: number;
export declare const MAX_SOUND_FILE_BYTES: number;

export declare function themesOf(app: unknown): PluginThemeAsset[];
export declare function mascotsOf(app: unknown): PluginMascotAsset[];
export declare function soundPacksOf(app: unknown): PluginSoundPackAsset[];
export declare function hasDeclarativeAssets(app: unknown): boolean;
export declare function isAssetOnlyManifest(app: unknown): boolean;
