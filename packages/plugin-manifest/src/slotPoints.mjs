import { checkExtensionSchema } from "./extensions.mjs";
import { ownsService, SERVICE_NAME, serviceScope } from "./names.mjs";

export const MAX_SLOT_POINTS = 16;
export const MAX_SLOT_POINT_PROPS = 32;
export const MAX_SLOT_POINT_PER_PLUGIN = 64;
export const SLOT_POINT_SURFACES = Object.freeze(["island", "desktop", "settings", "plugin-window", "side-dock", "clipboard"]);
export const SLOT_POINT_KINDS = Object.freeze(["list", "single"]);
export const SLOT_POINT_ACCEPTS = Object.freeze(["view", "react"]);
export const SLOT_PROP_NAME = /^[A-Za-z_$][A-Za-z0-9_$]{0,63}$/;
const FORBIDDEN_PROP_NAMES = new Set(["__proto__", "constructor", "prototype"]);

export const LEGACY_SLOT_OWNERS = Object.freeze({
  "desktop.widget/v1": Object.freeze(["@fuyu/base-desktop-widgets"]),
  "side-dock.action/v1": Object.freeze(["@fuyu/base-side-dock"]),
});

const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);
const cloneJson = (value) => (value === undefined ? undefined : JSON.parse(JSON.stringify(value)));

export function isAllowedSlotPropName(name) {
  return typeof name === "string" && SLOT_PROP_NAME.test(name) && !FORBIDDEN_PROP_NAMES.has(name);
}

export function canDeclareSlotPoint(pluginName, slotName, options = {}) {
  if (options.builtin === true) return true;
  if (typeof slotName !== "string" || !SERVICE_NAME.test(slotName)) return false;
  if (ownsService(pluginName, slotName)) return true;
  if (options.official === true && typeof pluginName === "string") {
    const grants = isObject(options.slotGrants) ? options.slotGrants : LEGACY_SLOT_OWNERS;
    const allowed = grants[slotName];
    if (Array.isArray(allowed) && allowed.includes(pluginName)) return true;
  }
  return false;
}

export function checkSlotPoints(app, pluginName, path, check, options = {}) {
  const value = app.slotPoints;
  if (value === undefined) return;
  if (!isObject(value)) return check.error(path, "type", `${path} must map slot point names to definitions`);
  const entries = Object.entries(value);
  if (entries.length > MAX_SLOT_POINTS) {
    check.error(path, "slot-point-limit", `${path}: at most ${MAX_SLOT_POINTS} slot points per plugin`);
  }
  const scope = serviceScope(pluginName);
  const permissionsCatalog = Array.isArray(options.permissionsCatalog) ? options.permissionsCatalog : [];
  for (const [slotName, spec] of entries) {
    const at = `${path}.${slotName}`;
    if (!SERVICE_NAME.test(slotName)) {
      check.error(at, "slot-point-name", `${at}: "${slotName}" must match <name>/v<version> (e.g. "${scope ? `${scope}.cards/v1` : "scope.slot/v1"}")`);
    } else if (!canDeclareSlotPoint(pluginName, slotName, options)) {
      const hint = scope ? `name it ${scope}.<slot>/v1` : "only a plugin named @scope/name, with a scope of lowercase letters, digits and dashes, can declare slot points";
      check.error(at, "slot-point-scope", `${at}: "${slotName}" is not under this plugin's scope; ${hint}`);
    }
    if (!isObject(spec)) {
      check.error(at, "type", `${at} must be an object`);
      continue;
    }
    if (spec.surface === undefined) {
      check.error(`${at}.surface`, "required", `${at}.surface is required`);
    } else if (typeof spec.surface !== "string" || !SLOT_POINT_SURFACES.includes(spec.surface)) {
      check.error(`${at}.surface`, "slot-point-surface", `${at}.surface must be one of ${SLOT_POINT_SURFACES.join(", ")}`);
    }
    if (spec.kind !== undefined && !SLOT_POINT_KINDS.includes(spec.kind)) {
      check.error(`${at}.kind`, "type", `${at}.kind must be one of ${SLOT_POINT_KINDS.join(", ")}`);
    }
    if (spec.perPlugin !== undefined && (!Number.isInteger(spec.perPlugin) || spec.perPlugin < 1 || spec.perPlugin > MAX_SLOT_POINT_PER_PLUGIN)) {
      check.error(`${at}.perPlugin`, "type", `${at}.perPlugin must be an integer from 1 to ${MAX_SLOT_POINT_PER_PLUGIN}`);
    }
    if (spec.max !== undefined) {
      if (!Number.isInteger(spec.max) || spec.max < 1) {
        check.error(`${at}.max`, "type", `${at}.max must be a positive integer`);
      } else if (spec.kind === "single" && spec.max !== 1) {
        check.error(`${at}.max`, "type", `${at}.max must be 1 when kind is "single"`);
      }
    }
    if (spec.groupBy !== undefined) {
      if (!isAllowedSlotPropName(spec.groupBy)) {
        check.error(`${at}.groupBy`, "type", `${at}.groupBy must be a valid property identifier`);
      } else if (spec.kind === "single") {
        check.error(`${at}.groupBy`, "type", `${at}.groupBy only applies when kind is "list"`);
      }
    }
    if (spec.accepts !== undefined) {
      if (!Array.isArray(spec.accepts) || spec.accepts.length === 0 || !spec.accepts.every((item) => SLOT_POINT_ACCEPTS.includes(item))) {
        check.error(`${at}.accepts`, "slot-point-accepts", `${at}.accepts must be a non-empty list of ${SLOT_POINT_ACCEPTS.join(", ")}`);
      } else if (new Set(spec.accepts).size !== spec.accepts.length) {
        check.warn(`${at}.accepts`, "duplicate", `${at}.accepts lists a mode more than once`);
      }
    }
    if (spec.meta !== undefined) {
      checkExtensionSchema(spec.meta, `${at}.meta`, check, "slot-point-schema");
    }
    if (spec.props !== undefined) {
      if (!Array.isArray(spec.props) || spec.props.length > MAX_SLOT_POINT_PROPS) {
        check.error(`${at}.props`, "slot-point-props", `${at}.props must be a list of 0-${MAX_SLOT_POINT_PROPS} property names`);
      } else {
        const seen = new Set();
        spec.props.forEach((prop, index) => {
          if (!isAllowedSlotPropName(prop)) {
            check.error(`${at}.props[${index}]`, "slot-point-props", `${at}.props[${index}] must be a safe property identifier`);
          } else if (seen.has(prop)) {
            check.warn(`${at}.props`, "duplicate", `${at}.props lists "${prop}" more than once`);
          } else {
            seen.add(prop);
          }
        });
      }
    }
    if (spec.permission !== undefined && spec.permission !== null) {
      if (typeof spec.permission !== "string" || !permissionsCatalog.includes(spec.permission)) {
        check.error(`${at}.permission`, "slot-point-permission", `${at}.permission must be null or one of ${permissionsCatalog.join(", ")}`);
      }
    }
    if (spec.description !== undefined && typeof spec.description !== "string") {
      check.localized(spec.description, `${at}.description`, false);
    } else if (typeof spec.description === "string" && spec.description.trim() === "") {
      check.error(`${at}.description`, "type", `${at}.description must not be empty`);
    }
    check.unknown(spec, ["surface", "kind", "perPlugin", "max", "groupBy", "accepts", "meta", "props", "permission", "description"], `${at}.`);
  }
}

export function slotPointsOf(app) {
  if (!isObject(app) || !isObject(app.slotPoints)) return {};
  const result = {};
  for (const [slotName, spec] of Object.entries(app.slotPoints)) {
    if (!SERVICE_NAME.test(slotName) || !isObject(spec) || typeof spec.surface !== "string" || !SLOT_POINT_SURFACES.includes(spec.surface)) continue;
    const kind = SLOT_POINT_KINDS.includes(spec.kind) ? spec.kind : "list";
    const perPlugin = Number.isInteger(spec.perPlugin) && spec.perPlugin >= 1 && spec.perPlugin <= MAX_SLOT_POINT_PER_PLUGIN ? spec.perPlugin : 4;
    const accepts = Array.isArray(spec.accepts) && spec.accepts.length > 0 && spec.accepts.every((item) => SLOT_POINT_ACCEPTS.includes(item))
      ? [...new Set(spec.accepts)]
      : [...SLOT_POINT_ACCEPTS];
    const props = Array.isArray(spec.props) ? [...new Set(spec.props.filter(isAllowedSlotPropName))] : [];
    result[slotName] = {
      surface: spec.surface,
      kind,
      perPlugin,
      ...(Number.isInteger(spec.max) && spec.max >= 1 ? { max: spec.max } : {}),
      ...(kind === "list" && isAllowedSlotPropName(spec.groupBy) ? { groupBy: spec.groupBy } : {}),
      accepts,
      ...(isObject(spec.meta) ? { meta: cloneJson(spec.meta) } : {}),
      props,
      permission: typeof spec.permission === "string" ? spec.permission : null,
      ...(spec.description !== undefined ? { description: typeof spec.description === "string" ? spec.description : { ...spec.description } } : {}),
    };
  }
  return result;
}
