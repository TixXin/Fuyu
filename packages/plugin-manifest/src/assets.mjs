export const MAX_THEMES = 16;
export const MAX_MASCOTS = 8;
export const MAX_SOUND_PACKS = 8;
export const ASSET_ID = /^[a-z0-9][a-z0-9.-]{0,63}$/;
export const MASCOT_KINDS = Object.freeze(["pixel", "vector"]);
export const THEME_EXTENSIONS = Object.freeze([".json"]);
export const MASCOT_PIXEL_FILE_EXTENSIONS = Object.freeze([".json"]);
export const MASCOT_PIXEL_SHEET_EXTENSIONS = Object.freeze([".webp", ".png"]);
export const MASCOT_VECTOR_FILE_EXTENSIONS = Object.freeze([".svg"]);
export const SOUND_EXTENSIONS = Object.freeze([".wav", ".mp3", ".ogg", ".m4a"]);
export const SOUND_EVENT_NAMES = Object.freeze([
  "start",
  "complete",
  "error",
  "approval",
  "question",
  "ack",
  "compact",
  "idle",
  "quotaLow",
  "quotaReset",
  "notify",
  "warning",
]);
export const MAX_THEME_ASSET_BYTES = 256 * 1024;
export const MAX_MASCOT_MANIFEST_BYTES = 64 * 1024;
export const MAX_MASCOT_SHEET_BYTES = 4 * 1024 * 1024;
export const MAX_MASCOT_VECTOR_BYTES = 256 * 1024;
export const MAX_SOUND_FILE_BYTES = 4 * 1024 * 1024;

const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);
const isText = (value) => typeof value === "string" && value.trim() !== "";

function safePath(path) {
  if (!isText(path) || path.includes("\\") || path.includes("\0") || path.startsWith("/") || /^[A-Za-z]:/.test(path)) return false;
  return path.split("/").every((part) => part !== "" && part !== "." && part !== "..");
}

function checkTextOrLocalized(value, at, check, required) {
  if (value === undefined) {
    if (required) check.error(at, "required", `${at} is required`);
    return;
  }
  if (typeof value === "string") {
    if (value.trim() === "") check.error(at, "type", `${at} must not be empty`);
    return;
  }
  check.localized(value, at, required);
}

function cloneTextOrLocalized(value) {
  if (typeof value === "string") return value.trim();
  if (isObject(value)) return { ...value };
  return undefined;
}

export function checkThemes(value, path, check) {
  if (value === undefined) return;
  if (!Array.isArray(value)) return check.error(path, "type", `${path} must be a list`);
  if (value.length > MAX_THEMES) check.error(path, "asset-limit", `${path}: at most ${MAX_THEMES} themes per plugin`);
  const ids = new Set();
  value.forEach((item, index) => {
    const at = `${path}[${index}]`;
    if (!isObject(item)) return check.error(at, "type", `${at} must be an object`);
    if (typeof item.id !== "string" || !ASSET_ID.test(item.id)) {
      check.error(`${at}.id`, "asset-id", `${at}.id must be 1-64 lowercase letters, digits, "." or "-", starting with a letter or digit`);
    } else if (ids.has(item.id)) {
      check.error(`${at}.id`, "duplicate", `${at}.id "${item.id}" is listed more than once`);
    } else {
      ids.add(item.id);
    }
    checkTextOrLocalized(item.name, `${at}.name`, check, true);
    checkTextOrLocalized(item.description, `${at}.description`, check, false);
    check.file(item.file, `${at}.file`, true, THEME_EXTENSIONS);
    check.unknown(item, ["id", "name", "description", "file"], `${at}.`);
  });
}

export function checkMascots(value, path, check) {
  if (value === undefined) return;
  if (!Array.isArray(value)) return check.error(path, "type", `${path} must be a list`);
  if (value.length > MAX_MASCOTS) check.error(path, "asset-limit", `${path}: at most ${MAX_MASCOTS} mascots per plugin`);
  const ids = new Set();
  value.forEach((item, index) => {
    const at = `${path}[${index}]`;
    if (!isObject(item)) return check.error(at, "type", `${at} must be an object`);
    if (typeof item.id !== "string" || !ASSET_ID.test(item.id)) {
      check.error(`${at}.id`, "asset-id", `${at}.id must be 1-64 lowercase letters, digits, "." or "-", starting with a letter or digit`);
    } else if (ids.has(item.id)) {
      check.error(`${at}.id`, "duplicate", `${at}.id "${item.id}" is listed more than once`);
    } else {
      ids.add(item.id);
    }
    checkTextOrLocalized(item.name, `${at}.name`, check, true);
    if (!MASCOT_KINDS.includes(item.kind)) {
      check.error(`${at}.kind`, "type", `${at}.kind must be one of ${MASCOT_KINDS.join(", ")}`);
    } else if (item.kind === "pixel") {
      check.file(item.file, `${at}.file`, true, MASCOT_PIXEL_FILE_EXTENSIONS);
      check.file(item.sheet, `${at}.sheet`, false, MASCOT_PIXEL_SHEET_EXTENSIONS);
    } else {
      check.file(item.file, `${at}.file`, true, MASCOT_VECTOR_FILE_EXTENSIONS);
      if (item.sheet !== undefined) {
        check.error(`${at}.sheet`, "type", `${at}.sheet is only allowed when kind is "pixel"`);
      }
    }
    check.unknown(item, ["id", "name", "kind", "file", "sheet"], `${at}.`);
  });
}

export function checkSoundPacks(value, path, check) {
  if (value === undefined) return;
  if (!Array.isArray(value)) return check.error(path, "type", `${path} must be a list`);
  if (value.length > MAX_SOUND_PACKS) check.error(path, "asset-limit", `${path}: at most ${MAX_SOUND_PACKS} sound packs per plugin`);
  const ids = new Set();
  value.forEach((item, index) => {
    const at = `${path}[${index}]`;
    if (!isObject(item)) return check.error(at, "type", `${at} must be an object`);
    if (typeof item.id !== "string" || !ASSET_ID.test(item.id)) {
      check.error(`${at}.id`, "asset-id", `${at}.id must be 1-64 lowercase letters, digits, "." or "-", starting with a letter or digit`);
    } else if (ids.has(item.id)) {
      check.error(`${at}.id`, "duplicate", `${at}.id "${item.id}" is listed more than once`);
    } else {
      ids.add(item.id);
    }
    checkTextOrLocalized(item.name, `${at}.name`, check, true);
    checkTextOrLocalized(item.description, `${at}.description`, check, false);
    if (item.dir === undefined) {
      check.error(`${at}.dir`, "required", `${at}.dir is required`);
    } else if (!safePath(item.dir)) {
      check.error(`${at}.dir`, "path", `${at}.dir must be a relative path inside the package, with "/" and no ".."`);
    }
    if (item.events === undefined) {
      check.error(`${at}.events`, "required", `${at}.events is required`);
    } else if (!isObject(item.events)) {
      check.error(`${at}.events`, "type", `${at}.events must map sound event names to audio files`);
    } else {
      const entries = Object.entries(item.events);
      if (entries.length === 0) {
        check.error(`${at}.events`, "required", `${at}.events must list at least one sound event`);
      }
      for (const [eventName, file] of entries) {
        if (!SOUND_EVENT_NAMES.includes(eventName)) {
          check.error(`${at}.events.${eventName}`, "sound-event", `${at}.events.${eventName}: unknown sound event (expected one of ${SOUND_EVENT_NAMES.join(", ")})`);
          continue;
        }
        check.file(file, `${at}.events.${eventName}`, true, SOUND_EXTENSIONS);
      }
    }
    check.unknown(item, ["id", "name", "description", "dir", "events"], `${at}.`);
  });
}

export function themesOf(app) {
  if (!isObject(app) || !Array.isArray(app.themes)) return [];
  return app.themes
    .filter((item) => isObject(item) && typeof item.id === "string" && ASSET_ID.test(item.id) && safePath(item.file))
    .map((item) => ({
      id: item.id,
      name: cloneTextOrLocalized(item.name),
      ...(item.description !== undefined ? { description: cloneTextOrLocalized(item.description) } : {}),
      file: item.file,
    }));
}

export function mascotsOf(app) {
  if (!isObject(app) || !Array.isArray(app.mascots)) return [];
  return app.mascots
    .filter((item) => isObject(item) && typeof item.id === "string" && ASSET_ID.test(item.id) && MASCOT_KINDS.includes(item.kind) && safePath(item.file))
    .map((item) => ({
      id: item.id,
      name: cloneTextOrLocalized(item.name),
      kind: item.kind,
      file: item.file,
      ...(typeof item.sheet === "string" && safePath(item.sheet) ? { sheet: item.sheet } : {}),
    }));
}

export function soundPacksOf(app) {
  if (!isObject(app) || !Array.isArray(app.soundPacks)) return [];
  return app.soundPacks
    .filter((item) => isObject(item) && typeof item.id === "string" && ASSET_ID.test(item.id) && safePath(item.dir) && isObject(item.events))
    .map((item) => {
      const events = {};
      for (const [eventName, file] of Object.entries(item.events)) {
        if (SOUND_EVENT_NAMES.includes(eventName) && safePath(file)) events[eventName] = file;
      }
      return {
        id: item.id,
        name: cloneTextOrLocalized(item.name),
        ...(item.description !== undefined ? { description: cloneTextOrLocalized(item.description) } : {}),
        dir: item.dir,
        events,
      };
    })
    .filter((item) => Object.keys(item.events).length > 0);
}

export function hasDeclarativeAssets(app) {
  return themesOf(app).length > 0 || mascotsOf(app).length > 0 || soundPacksOf(app).length > 0;
}

export function isAssetOnlyManifest(app) {
  if (!isObject(app)) return false;
  const hasHost = typeof app.host === "string" && app.host.trim() !== "";
  const hasClient = isObject(app.client) && Object.keys(app.client).length > 0;
  return !hasHost && !hasClient && hasDeclarativeAssets(app);
}
