import { loadNoticePause } from "../../lib/notice-pause/storage.ts";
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
export const FOREGROUND_READ_TIMEOUT_MS = 400;

function readWithin<T>(read: () => Promise<T>, timeoutMs: number): Promise<T | null> {
  return new Promise<T | null>((resolve) => {
    let settled = false;
    const finish = (value: T | null) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      resolve(value);
    };
    const timer = setTimeout(() => finish(null), timeoutMs);
    Promise.resolve()
      .then(read)
      .then(
        (value) => finish(value),
        () => finish(null),
      );
  });
}

export async function notifyUnlessGameQuiet(
  settings: TodoGameQuietSettings,
  read: ForegroundReads,
  notify: () => Promise<unknown>,
  timeoutMs = FOREGROUND_READ_TIMEOUT_MS,
): Promise<boolean> {
  if (loadNoticePause()) return false;
  const watchesApps = settings.gameModeApps.some((app) => app.action !== "tuck");
  if (settings.gameDoNotDisturb || watchesApps) {
    const [fullscreen, app] = await Promise.all([
      settings.gameDoNotDisturb ? readWithin(read.fullscreen, timeoutMs) : null,
      watchesApps ? readWithin(read.app, timeoutMs) : null,
    ]);
    if (gameModeQuiet(fullscreen?.active === true, settings, app?.process)) return false;
  }
  await notify();
  return true;
}
