import { SERVICE_NAME } from "./names.mjs";

export const ACTIVATION_KINDS = ["startup", "service", "command", "window", "schedule"];
export const SCHEDULE_LIMIT_MINUTES = 24 * 60;
const WINDOW = /^[a-z][a-z0-9-]{0,63}$/;
const COMMAND = /^[A-Za-z0-9][A-Za-z0-9._-]{0,127}$/;
const SCHEDULE = /^([1-9][0-9]{0,3})(m|h)$/;

export function parseActivation(text) {
  if (typeof text !== "string") return null;
  if (text === "startup") return { kind: "startup" };
  const at = text.indexOf(":");
  if (at < 0) return null;
  const kind = text.slice(0, at);
  const value = text.slice(at + 1);
  if (kind === "service") return SERVICE_NAME.test(value) ? { kind, service: value } : null;
  if (kind === "command") return COMMAND.test(value) ? { kind, command: value } : null;
  if (kind === "window") return WINDOW.test(value) ? { kind, window: value } : null;
  if (kind === "schedule") {
    const match = SCHEDULE.exec(value);
    if (!match) return null;
    const minutes = Number(match[1]) * (match[2] === "h" ? 60 : 1);
    return minutes <= SCHEDULE_LIMIT_MINUTES ? { kind, minutes } : null;
  }
  return null;
}

export function activationOf(app) {
  const list = Array.isArray(app?.activation) ? app.activation : [];
  const parsed = list.map(parseActivation).filter(Boolean);
  return parsed.length === 0 || parsed.some((condition) => condition.kind === "startup") ? null : parsed;
}

export function checkActivation(app, path, check) {
  const value = app.activation;
  if (value === undefined) return;
  if (!Array.isArray(value)) return check.error(path, "type", `${path} must be a list such as ["service:weather/v1"]`);
  if (value.length === 0) return check.error(path, "empty", `${path} needs at least one condition; leave it out to start with the app`);
  const seen = new Set();
  const provides = new Set([...(app.provides ?? []), ...(app.replaces ?? [])]);
  const commands = new Set((Array.isArray(app.commands) ? app.commands : []).map((command) => command?.id));
  const windows = new Set(Object.keys(app.client && typeof app.client === "object" ? app.client : {}));
  value.forEach((text, index) => {
    const at = `${path}[${index}]`;
    const condition = parseActivation(text);
    if (!condition) return check.error(at, "activation", `${at} must be "startup", "service:<name>/v<n>", "command:<id>", "window:<window>" or "schedule:<n>m|h" (at most 24 h)`);
    if (seen.has(text)) return check.error(at, "duplicate", `${at} repeats ${text}`);
    seen.add(text);
    if (condition.kind === "service" && !provides.has(condition.service)) check.error(at, "activation-service", `${at}: the plugin does not provide ${condition.service}, so nobody can ask for it`);
    if (condition.kind === "command" && !commands.has(condition.command)) check.error(at, "activation-command", `${at}: ${condition.command} is not one of the plugin's commands`);
    if (condition.kind === "window" && !windows.has(condition.window)) check.warn(at, "activation-window", `${at}: the plugin has no client part for ${condition.window}; it starts when that window connects`);
  });
  if (seen.has("startup") && seen.size > 1) check.warn(path, "activation-startup", `${path}: "startup" already starts the plugin with the app, so the other conditions do nothing`);
}
