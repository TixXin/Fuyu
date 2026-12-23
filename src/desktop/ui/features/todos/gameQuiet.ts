import { loadNoticePause } from "../../lib/notice-pause/storage.ts";
import { gameModeQuiet, ruleInForce, waitsUntilFilled, type AppInFront, type FullscreenPlace, type GameModeApp } from "../../lib/settings/gameModeApps.ts";

export type TodoGameQuietSettings = {
  gameDoNotDisturb: boolean;
  gameModeApps: readonly GameModeApp[];
};

export type ForegroundReads = {
  fullscreen: () => Promise<FullscreenPlace>;
  app: () => Promise<AppInFront | null>;
};

export const NO_GAME_QUIET: TodoGameQuietSettings = { gameDoNotDisturb: false, gameModeApps: [] };
export const FOREGROUND_READ_TIMEOUT_MS = 400;
const NO_FULLSCREEN: FullscreenPlace = { active: false, onIslandMonitor: false };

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
  const quieting = settings.gameModeApps.filter((app) => app.action !== "tuck");
  const watchesApps = quieting.length > 0;
  if (settings.gameDoNotDisturb || watchesApps) {
    const [fullscreen, app] = await Promise.all([
      settings.gameDoNotDisturb || quieting.some(waitsUntilFilled) ? readWithin(read.fullscreen, timeoutMs) : null,
      watchesApps ? readWithin(read.app, timeoutMs) : null,
    ]);
    const rule = ruleInForce(settings.gameModeApps, app, fullscreen ?? NO_FULLSCREEN);
    if (gameModeQuiet(fullscreen?.active === true, settings, rule)) return false;
  }
  await notify();
  return true;
}
