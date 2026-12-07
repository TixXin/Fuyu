import { gameModeQuiet, type GameModeApp } from "../../lib/settings/gameModeApps.ts";

export type TodoGameQuietSettings = {
  gameDoNotDisturb: boolean;
  gameModeApps: readonly GameModeApp[];
};

export type ForegroundReads = {
  fullscreen: () => Promise<{ active: boolean }>;
  app: () => Promise<{ process: string } | null>;
};

export const NO_GAME_QUIET: TodoGameQuietSettings = { gameDoNotDisturb: false, gameModeApps: [] };

export async function notifyUnlessGameQuiet(
  settings: TodoGameQuietSettings,
  read: ForegroundReads,
  notify: () => Promise<unknown>,
): Promise<boolean> {
  const watchesApps = settings.gameModeApps.some((app) => app.action !== "tuck");
  if (settings.gameDoNotDisturb || watchesApps) {
    const [fullscreen, app] = await Promise.all([
      settings.gameDoNotDisturb ? read.fullscreen().catch(() => null) : null,
      watchesApps ? read.app().catch(() => null) : null,
    ]);
    if (gameModeQuiet(fullscreen?.active === true, settings, app?.process)) return false;
  }
  await notify();
  return true;
}
