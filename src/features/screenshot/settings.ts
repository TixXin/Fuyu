export const SHORTCUT_ACTIONS = ["region", "copy", "text", "translate", "long", "record", "fullscreen", "last", "delayed", "pins"] as const;
export type ShortcutAction = (typeof SHORTCUT_ACTIONS)[number];

export const DELAY_SECONDS = [3, 5, 10] as const;
export type DelaySeconds = (typeof DELAY_SECONDS)[number];

export const CARD_SECONDS = [0, 3, 5, 8, 15, 30] as const;
export type CardSeconds = (typeof CARD_SECONDS)[number];

export const HISTORY_DAYS = [1, 7, 30, 90] as const;
export type HistoryDays = (typeof HISTORY_DAYS)[number];

export const RECORD_FPS = [30, 60] as const;
export type RecordFps = (typeof RECORD_FPS)[number];
export const RECORD_QUALITIES = ["standard", "high"] as const;
export type RecordQuality = (typeof RECORD_QUALITIES)[number];
export const RECORD_FORMATS = ["mp4", "gif"] as const;
export type RecordFormat = (typeof RECORD_FORMATS)[number];

export const SHORTCUT_PANEL_STATES = ["open", "collapsed", "off"] as const;
export type ShortcutPanelState = (typeof SHORTCUT_PANEL_STATES)[number];
export const SHORTCUT_PANEL_CORNERS = ["bl", "br", "tl", "tr"] as const;
export type ShortcutPanelCorner = (typeof SHORTCUT_PANEL_CORNERS)[number];

export type RecordSettings = {
  fps: RecordFps;
  quality: RecordQuality;
  systemAudio: boolean;
  microphone: boolean;
  format: RecordFormat;
  ownWindows: boolean;
};

export const SAVE_FORMATS = ["png", "jpeg", "webp"] as const;

export type SaveFormat = (typeof SAVE_FORMATS)[number];

export const AFTER_SELECTS = ["toolbar", "copy", "save", "both"] as const;

export type AfterSelect = (typeof AFTER_SELECTS)[number];

export type ScreenshotSettings = {
  shortcuts: Record<ShortcutAction, string>;
  printScreen: boolean;
  delaySeconds: DelaySeconds;
  saveFolder: string;
  saveFormat: SaveFormat;
  fileName: string;
  afterSelect: AfterSelect;
  cardSeconds: CardSeconds;
  historyDays: HistoryDays;
  historyText: boolean;
  agentSource: boolean;
  restorePins: boolean;
  askAi: boolean;
  shortcutPanel: ShortcutPanelState;
  shortcutCorner: ShortcutPanelCorner;
  record: RecordSettings;
  version: 2;
};

export const DEFAULT_SHORTCUTS: Record<ShortcutAction, string> = {
  region: "Ctrl+Shift+1",
  copy: "Ctrl+Shift+2",
  text: "Ctrl+Shift+3",
  translate: "Ctrl+Shift+4",
  long: "Ctrl+Shift+5",
  record: "Ctrl+Shift+6",
  fullscreen: "Ctrl+Shift+7",
  last: "",
  delayed: "",
  pins: "",
};

export const DEFAULT_SCREENSHOT_SETTINGS: ScreenshotSettings = {
  shortcuts: DEFAULT_SHORTCUTS,
  printScreen: false,
  delaySeconds: 3,
  saveFolder: "",
  saveFormat: "png",
  fileName: "",
  afterSelect: "toolbar",
  cardSeconds: 3,
  historyDays: 7,
  historyText: true,
  agentSource: true,
  restorePins: true,
  askAi: false,
  shortcutPanel: "open",
  shortcutCorner: "bl",
  record: { fps: 30, quality: "standard", systemAudio: true, microphone: false, format: "mp4", ownWindows: false },
  version: 2,
};

const MAX_FOLDER_CHARS = 1024;

function oneOf<T>(choices: readonly T[], value: unknown, fallback: T): T {
  return (choices as readonly unknown[]).includes(value) ? (value as T) : fallback;
}

function recordOf(value: unknown): RecordSettings {
  const saved = value && typeof value === "object" ? (value as Record<string, unknown>) : {};
  const fallback = DEFAULT_SCREENSHOT_SETTINGS.record;
  return {
    fps: oneOf(RECORD_FPS, saved.fps, fallback.fps),
    quality: oneOf(RECORD_QUALITIES, saved.quality, fallback.quality),
    systemAudio: typeof saved.systemAudio === "boolean" ? saved.systemAudio : fallback.systemAudio,
    microphone: saved.microphone === true,
    format: oneOf(RECORD_FORMATS, saved.format, fallback.format),
    ownWindows: saved.ownWindows === true,
  };
}

export const MAX_FILE_NAME_CHARS = 120;

export const DEFAULT_FILE_NAME = "Fuyu_{date}_{time}";

function fileNameOf(value: unknown) {
  const name = typeof value === "string" ? value.trim() : "";
  return name.length <= MAX_FILE_NAME_CHARS ? name : "";
}

function shortcutOf(value: unknown, fallback: string) {
  if (typeof value !== "string") return fallback;
  const trimmed = value.trim();
  return trimmed.length <= 64 ? trimmed : fallback;
}

export function normalizeScreenshotSettings(value: unknown): ScreenshotSettings {
  const saved = value && typeof value === "object" ? (value as Record<string, unknown>) : {};
  const shortcuts = saved.shortcuts && typeof saved.shortcuts === "object" ? (saved.shortcuts as Record<string, unknown>) : {};
  const folder = typeof saved.saveFolder === "string" ? saved.saveFolder.trim() : "";
  return {
    shortcuts: Object.fromEntries(SHORTCUT_ACTIONS.map((action) => [action, shortcutOf(shortcuts[action], DEFAULT_SHORTCUTS[action])])) as Record<ShortcutAction, string>,
    printScreen: saved.printScreen === true,
    delaySeconds: oneOf(DELAY_SECONDS, saved.delaySeconds, DEFAULT_SCREENSHOT_SETTINGS.delaySeconds),
    saveFolder: folder.length <= MAX_FOLDER_CHARS ? folder : "",
    saveFormat: oneOf(SAVE_FORMATS, saved.saveFormat, DEFAULT_SCREENSHOT_SETTINGS.saveFormat),
    fileName: fileNameOf(saved.fileName),
    afterSelect: oneOf(AFTER_SELECTS, saved.afterSelect, DEFAULT_SCREENSHOT_SETTINGS.afterSelect),
    cardSeconds: saved.version === 2 && (CARD_SECONDS as readonly unknown[]).includes(saved.cardSeconds) ? (saved.cardSeconds as CardSeconds) : DEFAULT_SCREENSHOT_SETTINGS.cardSeconds,
    historyDays: (HISTORY_DAYS as readonly unknown[]).includes(saved.historyDays) ? (saved.historyDays as HistoryDays) : DEFAULT_SCREENSHOT_SETTINGS.historyDays,
    historyText: saved.historyText !== false,
    agentSource: saved.agentSource !== false,
    restorePins: saved.restorePins !== false,
    askAi: saved.askAi === true,
    shortcutPanel: oneOf(SHORTCUT_PANEL_STATES, saved.shortcutPanel, DEFAULT_SCREENSHOT_SETTINGS.shortcutPanel),
    shortcutCorner: oneOf(SHORTCUT_PANEL_CORNERS, saved.shortcutCorner, DEFAULT_SCREENSHOT_SETTINGS.shortcutCorner),
    record: recordOf(saved.record),
    version: 2,
  };
}

export function shortcutConfig(settings: ScreenshotSettings) {
  return SHORTCUT_ACTIONS.map((action) => ({ action, shortcut: settings.shortcuts[action] }));
}

export function autoAfterSelect(mode: string | undefined, settings: ScreenshotSettings): Exclude<AfterSelect, "toolbar"> | null {
  return (mode === "region" || mode === "last") && settings.afterSelect !== "toolbar" ? settings.afterSelect : null;
}

export function saveFolderOf(settings: ScreenshotSettings) {
  return settings.saveFolder || undefined;
}

export function saveTargetOf(settings: ScreenshotSettings, folderName: string) {
  return { folder: saveFolderOf(settings), folderName, format: settings.saveFormat, fileName: settings.fileName || undefined };
}
