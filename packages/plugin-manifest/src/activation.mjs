import { SERVICE_NAME } from "./names.mjs";

export const ACTIVATION_KINDS = ["startup", "service", "command", "window", "schedule", "event", "uri", "cron", "extends"];
export const SCHEDULE_LIMIT_MINUTES = 24 * 60;
export const IDLE_UNLOAD_MINUTES = Object.freeze({ min: 5, max: 24 * 60 });
const WINDOW = /^[a-z][a-z0-9-]{0,63}$/;
const COMMAND = /^[A-Za-z0-9][A-Za-z0-9._-]{0,127}$/;
const SCHEDULE = /^([1-9][0-9]{0,3})(m|h)$/;
const EVENT_NAME = /^[A-Za-z][A-Za-z0-9]{0,63}$/;
const URI_PATH = /^[A-Za-z0-9][A-Za-z0-9._~-]{0,63}(?:\/[A-Za-z0-9._~-]{1,64}){0,7}$/;
const CRON_FIELDS = [
  ["minute", 0, 59],
  ["hour", 0, 23],
  ["day", 1, 31],
  ["month", 1, 12],
  ["weekday", 0, 7],
];

function cronField(text, min, max) {
  const values = new Set();
  for (const part of text.split(",")) {
    const match = /^(\*|(\d{1,2})(?:-(\d{1,2}))?)(?:\/(\d{1,2}))?$/.exec(part);
    if (!match) return null;
    const from = match[1] === "*" ? min : Number(match[2]);
    const to = match[1] === "*" ? max : match[3] === undefined ? (match[4] === undefined ? from : max) : Number(match[3]);
    const step = match[4] === undefined ? 1 : Number(match[4]);
    if (from < min || to > max || from > to || step < 1) return null;
    for (let value = from; value <= to; value += step) values.add(value);
  }
  return [...values].sort((a, b) => a - b);
}

export function parseCron(text) {
  if (typeof text !== "string") return null;
  const parts = text.trim().split(/\s+/);
  if (parts.length !== CRON_FIELDS.length) return null;
  const fields = {};
  for (let index = 0; index < CRON_FIELDS.length; index += 1) {
    const [name, min, max] = CRON_FIELDS[index];
    const values = cronField(parts[index], min, max);
    if (!values) return null;
    fields[name] = name === "weekday" ? [...new Set(values.map((value) => value % 7))].sort((a, b) => a - b) : values;
  }
  return fields;
}

export function cronMatches(fields, date) {
  return (
    fields.minute.includes(date.getMinutes()) &&
    fields.hour.includes(date.getHours()) &&
    fields.day.includes(date.getDate()) &&
    fields.month.includes(date.getMonth() + 1) &&
    fields.weekday.includes(date.getDay())
  );
}

function parseEvent(value) {
  const at = value.lastIndexOf("#");
  if (at < 0) return null;
  const service = value.slice(0, at);
  const event = value.slice(at + 1);
  return SERVICE_NAME.test(service) && EVENT_NAME.test(event) ? { kind: "event", service, event } : null;
}

export function parseActivation(text) {
  if (typeof text !== "string") return null;
  if (text === "startup") return { kind: "startup" };
  const at = text.indexOf(":");
  if (at < 0) return null;
  const kind = text.slice(0, at);
  const value = text.slice(at + 1);
  if (kind === "service" || kind === "extends") return SERVICE_NAME.test(value) ? { kind, service: value } : null;
  if (kind === "command") return COMMAND.test(value) ? { kind, command: value } : null;
  if (kind === "window") return WINDOW.test(value) ? { kind, window: value } : null;
  if (kind === "schedule") {
    const match = SCHEDULE.exec(value);
    if (!match) return null;
    const minutes = Number(match[1]) * (match[2] === "h" ? 60 : 1);
    return minutes <= SCHEDULE_LIMIT_MINUTES ? { kind, minutes } : null;
  }
  if (kind === "event") return parseEvent(value);
  if (kind === "uri") return value === "*" ? { kind, path: "*" } : URI_PATH.test(value) ? { kind, path: value } : null;
  if (kind === "cron") {
    const fields = parseCron(value);
    return fields ? { kind, cron: value.trim(), fields } : null;
  }
  return null;
}

export function activationOf(app) {
  const list = Array.isArray(app?.activation) ? app.activation : [];
  const parsed = list.map(parseActivation).filter(Boolean);
  return parsed.length === 0 || parsed.some((condition) => condition.kind === "startup") ? null : parsed;
}

function injected(app) {
  const inject = app.inject;
  if (Array.isArray(inject)) return inject;
  if (!inject || typeof inject !== "object") return [];
  return [inject.required, inject.optional].flatMap((list) => (Array.isArray(list) ? list : []));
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
  const inject = new Set(injected(app));
  value.forEach((text, index) => {
    const at = `${path}[${index}]`;
    const condition = parseActivation(text);
    if (!condition) {
      return check.error(
        at,
        "activation",
        `${at} must be "startup", "service:<name>/v<n>", "command:<id>", "window:<window>", "schedule:<n>m|h" (at most 24 h), "event:<service>/v<n>#<event>", "uri:<path>" or "uri:*", "cron:<minute> <hour> <day> <month> <weekday>", or "extends:<name>/v<n>"`,
      );
    }
    if (seen.has(text)) return check.error(at, "duplicate", `${at} repeats ${text}`);
    seen.add(text);
    if (condition.kind === "service" && !provides.has(condition.service)) check.error(at, "activation-service", `${at}: the plugin does not provide ${condition.service}, so nobody can ask for it`);
    if (condition.kind === "extends" && provides.has(condition.service)) check.error(at, "activation-extends", `${at}: the plugin provides ${condition.service} itself; write "service:${condition.service}" instead`);
    if (condition.kind === "command" && !commands.has(condition.command)) check.error(at, "activation-command", `${at}: ${condition.command} is not one of the plugin's commands`);
    if (condition.kind === "window" && !windows.has(condition.window)) check.warn(at, "activation-window", `${at}: the plugin has no client part for ${condition.window}; it starts when that window connects`);
    if (condition.kind === "event" && !inject.has(condition.service)) check.warn(at, "activation-event", `${at}: list ${condition.service} in inject, or the plugin cannot hear ${condition.event} once it starts`);
    if (condition.kind === "uri" && !inject.has("uri")) check.warn(at, "activation-uri", `${at}: list "uri" in inject and call ctx.uri.onOpen, or the link that starts the plugin goes unheard`);
  });
  if (seen.has("startup") && seen.size > 1) check.warn(path, "activation-startup", `${path}: "startup" already starts the plugin with the app, so the other conditions do nothing`);
}

export function parseIdleUnload(text) {
  if (typeof text !== "string") return null;
  const match = SCHEDULE.exec(text);
  if (!match) return null;
  const minutes = Number(match[1]) * (match[2] === "h" ? 60 : 1);
  return minutes >= IDLE_UNLOAD_MINUTES.min && minutes <= IDLE_UNLOAD_MINUTES.max ? minutes : null;
}

export function idleUnloadOf(app) {
  return activationOf(app) ? parseIdleUnload(app?.idleUnload) : null;
}

export function checkIdleUnload(app, path, check) {
  if (app.idleUnload === undefined) return;
  if (parseIdleUnload(app.idleUnload) === null) return check.error(path, "idle-unload", `${path} must be "<n>m" or "<n>h" between 5 minutes and 24 hours, such as "15m"`);
  if (!activationOf(app)) check.warn(path, "idle-unload-startup", `${path}: a plugin that starts with the app is never unloaded; give it activation conditions without "startup", or remove idleUnload`);
}
