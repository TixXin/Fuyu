import type { GameModeApp } from "./gameModeApps.ts";

export type TuckMode = "never" | "scenes" | "idle";
export type TuckScene = "fullscreen" | "maximized" | "browser" | "apps";

export const TUCK_MODES: readonly TuckMode[] = ["never", "scenes", "idle"];
export const TUCK_SCENES: readonly TuckScene[] = ["fullscreen", "maximized", "browser", "apps"];

type SceneSwitches = {
  gameAutoTuck: boolean;
  maximizedAutoTuck: boolean;
  browserAutoTuck: boolean;
  appAutoTuck: boolean;
};

export type TuckChoices = SceneSwitches & {
  autoTuck: boolean;
  tuckScenesKept: TuckScene[];
  gameModeApps: readonly GameModeApp[];
};

export type TuckPatch = Partial<Omit<TuckChoices, "gameModeApps">>;

export const TUCK_SCENE_KEYS = {
  fullscreen: "gameAutoTuck",
  maximized: "maximizedAutoTuck",
  browser: "browserAutoTuck",
  apps: "appAutoTuck",
} as const satisfies Record<TuckScene, keyof SceneSwitches>;

export function normalizeTuckScenes(value: unknown): TuckScene[] {
  return Array.isArray(value) ? TUCK_SCENES.filter((scene) => value.includes(scene)) : [];
}

export function hasAppsToTuck(apps: readonly GameModeApp[]) {
  return apps.some((app) => app.action !== "quiet");
}

function switchedOn(settings: SceneSwitches) {
  return TUCK_SCENES.filter((scene) => settings[TUCK_SCENE_KEYS[scene]]);
}

function tucksInScenes(settings: TuckChoices) {
  return switchedOn(settings).some((scene) => scene !== "apps" || hasAppsToTuck(settings.gameModeApps));
}

function switches(on: readonly TuckScene[]): SceneSwitches {
  return {
    gameAutoTuck: on.includes("fullscreen"),
    maximizedAutoTuck: on.includes("maximized"),
    browserAutoTuck: on.includes("browser"),
    appAutoTuck: on.includes("apps"),
  };
}

export function tuckModeOf(settings: TuckChoices): TuckMode {
  if (settings.autoTuck) return "idle";
  return tucksInScenes(settings) ? "scenes" : "never";
}

export function tuckModePatch(settings: TuckChoices, mode: TuckMode): TuckPatch {
  if (mode === tuckModeOf(settings)) return {};
  if (mode === "idle") return { autoTuck: true };
  if (mode === "never") {
    const tuckScenesKept = tucksInScenes(settings) ? switchedOn(settings) : settings.tuckScenesKept;
    return { autoTuck: false, ...switches([]), tuckScenesKept };
  }
  if (tucksInScenes(settings)) return { autoTuck: false };
  const kept = settings.tuckScenesKept.length > 0 ? settings.tuckScenesKept : (["fullscreen", "apps"] as const);
  const restored = { autoTuck: false, ...switches(kept), tuckScenesKept: [] };
  return tucksInScenes({ ...settings, ...restored }) ? restored : { ...restored, gameAutoTuck: true };
}

export function tuckScenePatch(settings: TuckChoices, scene: TuckScene, on: boolean): TuckPatch {
  const patch: TuckPatch = { [TUCK_SCENE_KEYS[scene]]: on };
  const emptied = !on && tucksInScenes(settings) && !tucksInScenes({ ...settings, ...patch });
  return emptied ? { ...patch, tuckScenesKept: switchedOn(settings) } : patch;
}
