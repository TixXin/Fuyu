export type GameModeAppAction = "tuck" | "quiet" | "both";

export type GameModeApp = { process: string; name: string; action: GameModeAppAction; onlyWhenFilled?: true };

export type FullscreenPlace = { active: boolean; onIslandMonitor: boolean };

export type AppInFront = { process: string; onIslandMonitor: boolean; maximized?: boolean };

export type AppToAddProblem = "unusable" | "listed" | "full";

export const GAME_MODE_APP_ACTIONS: readonly GameModeAppAction[] = ["both", "tuck", "quiet"];
export const MAX_GAME_MODE_APPS = 50;
const MAX_TEXT = 128;
const NOT_A_PROGRAM = /[<>:"|?*]|\.(?:lnk|url|app)$/i;

export function processKey(process: string) {
  return process.trim().toLowerCase().replace(/\.exe$/, "");
}

export function processName(written: string) {
  const text = written.trim();
  const path = text.startsWith('"') ? text.slice(1).split('"')[0] : text.match(/^.+?\.exe(?=\s)/i)?.[0] ?? text;
  return (path.split(/[\\/]/).pop() ?? "").trim();
}

function text(value: unknown) {
  return typeof value === "string" ? value.trim().slice(0, MAX_TEXT) : "";
}

export function normalizeAppList<T>(value: unknown, build: (app: { process: string; name: string }, raw: Record<string, unknown>) => T): T[] {
  if (!Array.isArray(value)) return [];
  const seen = new Set<string>();
  const apps: T[] = [];
  for (const item of value) {
    if (!item || typeof item !== "object") continue;
    const raw = item as Record<string, unknown>;
    const process = typeof raw.process === "string" ? processName(raw.process).slice(0, MAX_TEXT) : "";
    const key = processKey(process);
    if (!key || seen.has(key)) continue;
    seen.add(key);
    const name = text(raw.name);
    apps.push(build({ process, name: name && name !== text(raw.process) ? name : process }, raw));
    if (apps.length >= MAX_GAME_MODE_APPS) break;
  }
  return apps;
}

export function normalizeGameModeApps(value: unknown): GameModeApp[] {
  return normalizeAppList(value, (app, raw) => ({
    ...app,
    action: GAME_MODE_APP_ACTIONS.includes(raw.action as GameModeAppAction) ? (raw.action as GameModeAppAction) : "both",
    ...(raw.onlyWhenFilled === true ? { onlyWhenFilled: true as const } : {}),
  }));
}

export function findGameModeApp<T extends { process: string }>(apps: readonly T[], process: string | null | undefined) {
  if (!process) return null;
  const key = processKey(process);
  return key ? apps.find((app) => processKey(app.process) === key) ?? null : null;
}

export function appToAddProblem(apps: readonly { process: string }[], written: string): AppToAddProblem | null {
  const process = processName(written);
  if (!processKey(process) || NOT_A_PROGRAM.test(process)) return "unusable";
  if (findGameModeApp(apps, process)) return "listed";
  return apps.length >= MAX_GAME_MODE_APPS ? "full" : null;
}

export function waitsUntilFilled(app: GameModeApp) {
  return app.onlyWhenFilled === true && app.action !== "quiet";
}

export function fillsItsScreen(app: AppInFront, fullscreen: FullscreenPlace) {
  return app.maximized === true || (fullscreen.active && fullscreen.onIslandMonitor === app.onIslandMonitor);
}

export function ruleInForce(apps: readonly GameModeApp[], app: AppInFront | null | undefined, fullscreen: FullscreenPlace): GameModeApp | null {
  const listed = findGameModeApp(apps, app?.process);
  if (!app || !listed) return null;
  return waitsUntilFilled(listed) && !fillsItsScreen(app, fullscreen) ? null : listed;
}

export function gameModeQuiet(
  fullscreenActive: boolean,
  settings: { gameDoNotDisturb: boolean },
  rule: GameModeApp | null,
): boolean {
  return (fullscreenActive && settings.gameDoNotDisturb) || (rule !== null && rule.action !== "tuck");
}

export function addGameModeApp(apps: readonly GameModeApp[], process: string, name = ""): GameModeApp[] {
  if (appToAddProblem(apps, process)) return [...apps];
  return normalizeGameModeApps([...apps, { process, name: name || process, action: "both" }]);
}
