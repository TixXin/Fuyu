export const MOBILE_LEVELS = ["read", "write", "control"];
export const MAX_MOBILE_SURFACES = 8;
export const MAX_MOBILE_MEMBERS = 16;
export const MOBILE_SURFACE_ID = /^[a-z][a-z0-9-]{0,31}$/;
export const MOBILE_MEMBER = /^[A-Za-z][A-Za-z0-9]{0,31}$/;

const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);

function checkMobileMembers(value, path, check, required) {
  if (value === undefined && !required) return;
  if (!Array.isArray(value) || (required && value.length === 0) || value.length > MAX_MOBILE_MEMBERS) {
    return check.error(path, "type", `${path} must list ${required ? "1" : "0"}-${MAX_MOBILE_MEMBERS} names`);
  }
  value.forEach((item, index) => {
    if (typeof item !== "string" || !MOBILE_MEMBER.test(item)) check.error(`${path}[${index}]`, "type", `${path}[${index}] must be a name like getQuotes`);
  });
  if (new Set(value).size !== value.length) check.error(path, "duplicate", `${path} lists a name twice`);
}

function checkMobileView(surface, at, check, commands) {
  const command = Array.isArray(commands) ? commands.find((item) => isObject(item) && item.id === surface.view) : undefined;
  if (typeof surface.view !== "string") check.error(`${at}.view`, "type", `${at}.view must be the id of a view command`);
  else if (!command) check.error(`${at}.view`, "unknown-command", `${at}.view ${surface.view} is not a command of this plugin`);
  else if (command.mode !== "view") check.error(`${at}.view`, "not-view", `${at}.view ${surface.view} must be a command with mode "view"`);
  if (surface.methods !== undefined) check.error(`${at}.methods`, "view-methods", `${at}.methods must be left out when the surface has a view: the phone gets refresh and the view's actions`);
  if (surface.events !== undefined) check.error(`${at}.events`, "view-events", `${at}.events must be left out when the surface has a view`);
  const stale = surface.staleAfterMs;
  if (stale !== undefined && (!Number.isInteger(stale) || stale < 10000 || stale > 86400000)) check.error(`${at}.staleAfterMs`, "type", `${at}.staleAfterMs must be a whole number of milliseconds from 10000 to 86400000`);
}

export function checkMobile(value, path, check, commands) {
  if (value === undefined) return;
  if (!isObject(value)) return check.error(path, "type", `${path} must be { surfaces: [...] }`);
  check.unknown(value, ["surfaces"], `${path}.`);
  const surfaces = value.surfaces;
  if (!Array.isArray(surfaces) || surfaces.length === 0 || surfaces.length > MAX_MOBILE_SURFACES) {
    return check.error(`${path}.surfaces`, "type", `${path}.surfaces must list 1-${MAX_MOBILE_SURFACES} surfaces`);
  }
  const ids = new Set();
  surfaces.forEach((surface, index) => {
    const at = `${path}.surfaces[${index}]`;
    if (!isObject(surface)) return check.error(at, "type", `${at} must be { id, level, methods, events? }`);
    if (typeof surface.id !== "string" || !MOBILE_SURFACE_ID.test(surface.id)) check.error(`${at}.id`, "type", `${at}.id must be 1-32 lowercase letters, digits or -, starting with a letter`);
    else if (ids.has(surface.id)) check.error(`${at}.id`, "duplicate", `${at}.id ${surface.id} is used twice`);
    else ids.add(surface.id);
    if (!MOBILE_LEVELS.includes(surface.level)) check.error(`${at}.level`, "type", `${at}.level must be one of ${MOBILE_LEVELS.join(", ")}`);
    if (surface.view === undefined) {
      checkMobileMembers(surface.methods, `${at}.methods`, check, true);
      if (surface.staleAfterMs !== undefined) check.error(`${at}.staleAfterMs`, "type", `${at}.staleAfterMs only applies to surfaces with a view`);
    } else {
      checkMobileView(surface, at, check, commands);
    }
    checkMobileMembers(surface.events, `${at}.events`, check, false);
    check.unknown(surface, ["id", "level", "methods", "events", "view", "staleAfterMs"], `${at}.`);
  });
}
