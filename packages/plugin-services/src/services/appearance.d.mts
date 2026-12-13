import type { ServiceDefinition } from "../define.mjs";

/** How the island draws its jellyfish: the smooth vector one, or one of the pixel looks. */
export type JellyfishStyle = "vector" | "flat" | "sticker" | "mono" | "neon" | "chunky" | "fine";

export type ThemeMode = "dark" | "light" | "system";
export type ResolvedTheme = "dark" | "light";
export type AppearanceMode = "classic" | "liquidGlass";
export type IslandForm = "auto" | "top" | "pill" | "notch";
export type MascotMood = "idle" | "running" | "waiting" | "failed" | "done" | "sleep" | "stale" | "compacting" | "playing" | "focus";

export declare const JELLYFISH_STYLES: readonly JellyfishStyle[];
export declare const THEME_MODES: readonly ThemeMode[];
export declare const RESOLVED_THEMES: readonly ResolvedTheme[];
export declare const APPEARANCE_MODES: readonly AppearanceMode[];
export declare const ISLAND_FORMS: readonly IslandForm[];
export declare const MASCOT_MOODS: readonly MascotMood[];

export type Appearance = {
  jellyfishStyle: JellyfishStyle;
  themeMode: ThemeMode;
  resolvedTheme: ResolvedTheme;
  accentColor: string | null;
  appearanceMode: AppearanceMode;
  islandForm: IslandForm;
  /** When the island last reported its look, in ms since the epoch; `0` before it ever has. */
  at: number;
};

export type AppearanceThemeSummary = {
  id: string;
  name: string | Record<string, string>;
  description?: string | Record<string, string>;
  plugin: string | null;
  builtin: boolean;
};

export type AppearanceReportParams = {
  jellyfishStyle: JellyfishStyle;
  themeMode?: ThemeMode;
  resolvedTheme?: ResolvedTheme;
  accentColor?: string | null;
  appearanceMode?: AppearanceMode;
  islandForm?: IslandForm;
};

export type MascotMoodEntry = {
  id: string;
  plugin: string | null;
  source: string;
  mood: MascotMood;
  priority: number;
  updatedAt: number;
  expiresAt: number | null;
};

export type SetMascotMoodParams = {
  mood: string;
  source?: string;
  priority?: number;
  expiresInMs?: number;
};

export type ClearMascotMoodParams = {
  source?: string;
};

export type AppearanceMethods = {
  /** The island's current look. */
  get(): Appearance;
  /** Alias for `get()`, returning the current read-only appearance state. */
  current(): Appearance;
  /** Built-in and plugin-contributed themes declared via `fuyu.themes`. */
  themes(): AppearanceThemeSummary[];
  /** Only Fuyu's own island window may call this; plugins get the error code `forbidden`. */
  report(params: AppearanceReportParams): Appearance;
  /** Submit a mascot mood signal from a plugin or built-in source (unknown moods fall back safely to `"idle"`). */
  setMood(params: SetMascotMoodParams): MascotMoodEntry;
  /** Clear a previously submitted mascot mood signal. */
  clearMood(params?: ClearMascotMoodParams): { cleared: boolean };
  /** List currently active mascot mood signals. */
  moods(): MascotMoodEntry[];
};

export type AppearanceEvents = {
  /** Fired when the user picks another look, theme mode, form, or when plugin themes change. */
  changed: Appearance;
  /** Fired when active mascot mood signals change. */
  moodChanged: { entries: MascotMoodEntry[] };
};

/** @since 0.3.17-beta.5 */
export declare const appearanceV1: ServiceDefinition<AppearanceMethods, AppearanceEvents, Record<never, never>>;
