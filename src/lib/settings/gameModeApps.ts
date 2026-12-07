export type GameModeAppAction = "tuck" | "quiet" | "both";

export type GameModeApp = { process: string; name: string; action: GameModeAppAction };

export const GAME_MODE_APP_ACTIONS: readonly GameModeAppAction[] = ["both", "tuck", "quiet"];
export const MAX_GAME_MODE_APPS = 50;
const MAX_TEXT = 128;

export function processKey(process: string) {
  return process.trim().toLowerCase().replace(/\.exe$/, "");
}

function text(value: unknown) {
  return typeof value === "string" ? value.trim().slice(0, MAX_TEXT) : "";
}

export function normalizeGameModeApps(value: unknown): GameModeApp[] {
  if (!Array.isArray(value)) return [];
  const seen = new Set<string>();
  const apps: GameModeApp[] = [];
  for (const item of value) {
    if (!item || typeof item !== "object") continue;
    const raw = item as Record<string, unknown>;
    const process = text(raw.process);
    const key = processKey(process);
    if (!key || seen.has(key)) continue;
    seen.add(key);
    const action = GAME_MODE_APP_ACTIONS.includes(raw.action as GameModeAppAction) ? (raw.action as GameModeAppAction) : "both";
    apps.push({ process, name: text(raw.name) || process, action });
    if (apps.length >= MAX_GAME_MODE_APPS) break;
  }
  return apps;
}

export function findGameModeApp(apps: readonly GameModeApp[], process: string | null | undefined) {
  if (!process) return null;
  const key = processKey(process);
  return key ? apps.find((app) => processKey(app.process) === key) ?? null : null;
}

export function gameModeQuiet(
  fullscreenActive: boolean,
  settings: { gameDoNotDisturb: boolean; gameModeApps?: readonly GameModeApp[] },
  process: string | null | undefined,
): boolean {
  const listed = findGameModeApp(settings.gameModeApps ?? [], process);
  return (fullscreenActive && settings.gameDoNotDisturb) || (listed !== null && listed.action !== "tuck");
}

export function addGameModeApp(apps: readonly GameModeApp[], process: string, name = ""): GameModeApp[] {
  if (findGameModeApp(apps, process) || !processKey(process)) return [...apps];
  return normalizeGameModeApps([...apps, { process, name: name || process, action: "both" }]);
}
