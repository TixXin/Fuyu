import { MAX_COMMAND_PAYLOAD_TYPES, SEMANTIC_PAYLOAD_TYPES, isSemanticPayloadType } from "./intents.mjs";

export const COMMAND_MENUS = ["island", "tray"];
export const COMMAND_MODES = ["run", "view"];
export const MAX_FALLBACK_COMMANDS = 2;
export const MAX_COMMAND_KEYWORDS = 16;
export const MAX_COMMAND_WHEN_APPS = 32;
export const MAX_COMMAND_WHEN_APP_LENGTH = 128;

const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);
const isText = (value) => typeof value === "string" && value.trim() !== "";

function checkCommandPayloads(value, path, check) {
  if (value === undefined) return;
  if (!Array.isArray(value)) return check.error(path, "type", `${path} must be a list of semantic payload types`);
  if (value.length > MAX_COMMAND_PAYLOAD_TYPES) {
    check.error(path, "too-many", `${path}: at most ${MAX_COMMAND_PAYLOAD_TYPES} payload types`);
  }
  const seen = new Set();
  value.forEach((item, index) => {
    if (!isSemanticPayloadType(item)) {
      check.error(`${path}[${index}]`, "command-payload-type", `${path}[${index}] must be one of ${SEMANTIC_PAYLOAD_TYPES.join(", ")} or json/<schema>`);
      return;
    }
    if (seen.has(item)) check.warn(path, "duplicate", `${path} lists "${item}" more than once`);
    seen.add(item);
  });
}

export function checkCommandWhen(value, path, check) {
  if (value === undefined) return;
  if (!isObject(value)) return check.error(path, "type", `${path} must be an object such as { app: ["Code"] }`);
  if (value.app !== undefined) {
    if (!Array.isArray(value.app) || value.app.length === 0) {
      check.error(`${path}.app`, "type", `${path}.app must be a non-empty list of application names`);
    } else {
      if (value.app.length > MAX_COMMAND_WHEN_APPS) {
        check.error(`${path}.app`, "too-many", `${path}.app: at most ${MAX_COMMAND_WHEN_APPS} application names`);
      }
      check.strings(
        value.app,
        `${path}.app`,
        (item) => isText(item) && item.trim().length <= MAX_COMMAND_WHEN_APP_LENGTH,
        `non-empty text up to ${MAX_COMMAND_WHEN_APP_LENGTH} characters`,
      );
    }
  }
  check.unknown(value, ["app"], `${path}.`);
}

export function checkCommands(
  value,
  path,
  check,
  { permissions = [], surfaces = [], allowedSurfaces = ["macos-widget"], appKey = "fuyu", builtin = false } = {},
) {
  if (value === undefined) return;
  if (!Array.isArray(value)) return check.error(path, "type", `${path} must be a list`);
  const ids = new Set();
  let fallbacks = 0;
  const declaredPermissions = Array.isArray(permissions) ? permissions : [];
  const declaredSurfaces = Array.isArray(surfaces) ? surfaces : [];
  value.forEach((command, index) => {
    const at = `${path}[${index}]`;
    if (!isObject(command)) return check.error(at, "type", `${at} must be an object`);
    if (!isText(command.id)) check.error(`${at}.id`, "required", `${at}.id is required`);
    else if (ids.has(command.id)) check.error(`${at}.id`, "duplicate", `command id "${command.id}" is used twice`);
    ids.add(command.id);
    check.localized(command.title, `${at}.title`, true);
    if (command.keybinding !== undefined && !isText(command.keybinding)) check.error(`${at}.keybinding`, "type", `${at}.keybinding must be text`);
    check.strings(command.menus, `${at}.menus`, (item) => COMMAND_MENUS.includes(item), `one of ${COMMAND_MENUS.join(", ")}`);
    check.strings(command.surfaces, `${at}.surfaces`, (item) => allowedSurfaces.includes(item), `one of ${allowedSurfaces.join(", ")}`);
    if (Array.isArray(command.surfaces)) {
      for (const surface of command.surfaces) {
        if (allowedSurfaces.includes(surface) && !declaredSurfaces.includes(surface)) {
          check.error(`${at}.surfaces`, "command-surface-undeclared", `${at}.surfaces lists "${surface}", which requires "${surface}" in ${appKey}.surfaces`);
        }
      }
    }
    if (command.mode !== undefined && !COMMAND_MODES.includes(command.mode)) check.error(`${at}.mode`, "type", `${at}.mode must be one of ${COMMAND_MODES.join(", ")}`);
    if (command.fallback !== undefined && typeof command.fallback !== "boolean") check.error(`${at}.fallback`, "type", `${at}.fallback must be true or false`);
    if (command.fallback === true) fallbacks += 1;
    check.strings(command.keywords, `${at}.keywords`, isText, "text");
    if (Array.isArray(command.keywords) && command.keywords.length > MAX_COMMAND_KEYWORDS) check.error(`${at}.keywords`, "too-many", `${at}.keywords: at most ${MAX_COMMAND_KEYWORDS} keywords`);
    if (command.focusIsland !== undefined && typeof command.focusIsland !== "boolean") {
      check.error(`${at}.focusIsland`, "type", `${at}.focusIsland must be true or false`);
    }
    if (command.captureSelection !== undefined && typeof command.captureSelection !== "boolean") {
      check.error(`${at}.captureSelection`, "type", `${at}.captureSelection must be true or false`);
    } else if (command.captureSelection === true && !builtin && !declaredPermissions.includes("selection:read")) {
      check.error(`${at}.captureSelection`, "command-selection-permission", `${at}.captureSelection requires "selection:read" in ${appKey}.permissions`);
    }
    checkCommandWhen(command.when, `${at}.when`, check);
    checkCommandPayloads(command.accepts, `${at}.accepts`, check);
    checkCommandPayloads(command.produces, `${at}.produces`, check);
    check.unknown(command, ["id", "title", "keybinding", "menus", "surfaces", "mode", "fallback", "keywords", "focusIsland", "captureSelection", "when", "accepts", "produces"], `${at}.`);
  });
  if (fallbacks > MAX_FALLBACK_COMMANDS) check.error(path, "too-many", `${path}: at most ${MAX_FALLBACK_COMMANDS} commands can be fallback commands`);
}
