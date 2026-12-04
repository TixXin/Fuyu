import { AssertionError } from "node:assert";
import { inspect, isDeepStrictEqual } from "node:util";

const LOG_LINES = 8;

export function matches(value, pattern) {
  if (typeof pattern === "function") return Boolean(pattern(value));
  if (pattern instanceof RegExp) return typeof value === "string" && pattern.test(value);
  if (Array.isArray(pattern)) return isDeepStrictEqual(value, pattern);
  if (pattern && typeof pattern === "object") {
    if (!value || typeof value !== "object") return false;
    return Object.entries(pattern).every(([key, inner]) => matches(value[key], inner));
  }
  return Object.is(value, pattern);
}

const show = (value) => inspect(value, { depth: 4, breakLength: 120 });

function fail(message, operator, actual, expected) {
  throw new AssertionError({ message, operator, actual, expected });
}

function recentLogs(logs) {
  return logs
    .filter((entry) => entry.type === "error" || entry.type === "warn")
    .slice(-LOG_LINES)
    .map((entry) => `  ${entry.type} [${entry.name}] ${entry.text.split("\n").slice(0, 4).join("\n    ")}`);
}

export function expectStatus({ id, status, logs }, state) {
  if (status?.state === state) return status;
  const lines = [`${id} is ${status ? status.state : "not loaded"}, expected ${state}`];
  if (status?.waitingFor?.length) lines.push(`it waits for ${status.waitingFor.join(", ")}: give it a fake with host.provide(definition, fake) or createTestHost({ services })`);
  if (status?.error) lines.push(`error: ${status.error}`);
  if (status?.reason) lines.push(`reason: ${status.reason}`);
  if (status?.blocked) lines.push(`blocked: ${show(status.blocked)}`);
  if (status?.undeclared) lines.push(`used without declaring it in package.json: ${show(status.undeclared)}`);
  const logLines = recentLogs(logs);
  if (logLines.length > 0) lines.push("recent warnings and errors:", ...logLines);
  return fail(lines.join("\n"), "expectStatus", status?.state ?? null, state);
}

function listOf(items, empty) {
  return items.length === 0 ? empty : items.map((item) => `  ${show(item)}`).join("\n");
}

export function expectNotified(notifications, pattern) {
  const found = notifications.find((notice) => matches(notice, pattern));
  if (found) return found;
  return fail(`no notification matches ${show(pattern)}; sent:\n${listOf(notifications, "  (none)")}`, "expectNotified", notifications, pattern);
}

export function expectCalled(calls, service, method, pattern) {
  const own = calls.filter((call) => call.service === service);
  const found = own.find((call) => (method === undefined || call.method === method) && (pattern === undefined || matches(call.params, pattern)));
  if (found) return found;
  const wanted = `${service}${method ? ` ${method}` : ""}${pattern === undefined ? "" : ` with ${show(pattern)}`}`;
  const made = listOf(own.map(({ method: name, params }) => ({ method: name, params })), `  (no calls to ${service})`);
  return fail(`the plugin did not call ${wanted}; calls made:\n${made}`, "expectCalled", own, pattern);
}

export function expectPublished(published, topic, pattern) {
  const own = published.filter((message) => message.topic === topic);
  const found = [...own].reverse().find((message) => pattern === undefined || matches(message.data, pattern));
  if (found) return found.data;
  const topics = [...new Set(published.map((message) => message.topic))];
  const detail = own.length > 0 ? `published to ${topic}:\n${listOf(own.map((message) => message.data), "")}` : `topics published: ${topics.length > 0 ? topics.join(", ") : "(none)"}`;
  return fail(`the plugin published nothing to ${topic}${pattern === undefined ? "" : ` matching ${show(pattern)}`}; ${detail}`, "expectPublished", own, pattern);
}
