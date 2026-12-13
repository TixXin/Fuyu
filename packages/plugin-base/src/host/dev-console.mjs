import { randomBytes, timingSafeEqual } from "node:crypto";
import { once } from "node:events";
import { chmodSync, mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import inspector from "node:inspector";
import { join } from "node:path";
import { performance } from "node:perf_hooks";
import { Context } from "cordis";
import { MEMBER_NAME, SERVICE_NAME } from "../services.mjs";
import { pluginId } from "./clients.mjs";
import { DEV_LOG_DIR } from "./dev-log.mjs";
import { eventKey, serviceError } from "./services.mjs";

export const DEV_CONSOLE_FILE = "console.json";
export const DEV_CONSOLE_PROTOCOL = 1;
export const DEV_CONSOLE_PATH = "/v1";
const BODY_LIMIT = 1024 * 1024;
const LOOPBACK = "127.0.0.1";
const INSPECTOR_PORT = 9229;

const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);

function refused(code, message, status) {
  return Object.assign(serviceError(code, message), { status });
}

function sameToken(given, token) {
  if (typeof given !== "string" || given.length !== token.length) return false;
  return timingSafeEqual(Buffer.from(given), Buffer.from(token));
}

function failure(error) {
  const code = typeof error?.code === "string" && error.code ? error.code : "failed";
  return { code, message: String(error?.message ?? error), ...(error?.data === undefined ? {} : { data: error.data }) };
}

async function bodyOf(request) {
  const chunks = [];
  let size = 0;
  for await (const chunk of request) {
    size += chunk.length;
    if (size > BODY_LIMIT) throw refused("too-large", `a request is at most ${BODY_LIMIT} bytes`, 413);
    chunks.push(chunk);
  }
  try {
    return JSON.parse(Buffer.concat(chunks).toString("utf8"));
  } catch {
    throw refused("bad-params", "the request is not JSON", 400);
  }
}

function checkName(kind, value, pattern, example) {
  if (typeof value !== "string" || !pattern.test(value)) throw refused("bad-params", `${String(value)} is not ${kind} like ${example}`, 400);
}

export class DevConsole {
  constructor({ dir, devLog, services, activities = null }) {
    this.folder = join(dir, DEV_LOG_DIR);
    this.file = join(this.folder, DEV_CONSOLE_FILE);
    this.devLog = devLog;
    this.services = services;
    this.activities = activities;
    this.running = null;
  }

  sync() {
    if (this.devLog.devIds().length > 0) this.open().catch(() => {});
    else void this.close();
  }

  open() {
    this.running ??= this.start();
    return this.running;
  }

  async start() {
    const token = randomBytes(32).toString("hex");
    const opened = { token, port: 0, server: null };
    opened.server = createServer((request, response) => void this.serve(request, response, opened));
    opened.server.listen(0, LOOPBACK);
    await once(opened.server, "listening");
    opened.server.unref();
    opened.port = opened.server.address().port;
    mkdirSync(this.folder, { recursive: true, mode: 0o700 });
    try {
      chmodSync(this.folder, 0o700);
    } catch {}
    rmSync(`${this.file}.tmp`, { force: true });
    writeFileSync(`${this.file}.tmp`, `${JSON.stringify({ protocol: DEV_CONSOLE_PROTOCOL, pid: process.pid, port: opened.port, token, startedAt: Date.now() })}\n`, { mode: 0o600 });
    renameSync(`${this.file}.tmp`, this.file);
    return opened;
  }

  async close() {
    const running = this.running;
    if (!running) return;
    this.running = null;
    const opened = await running.catch(() => null);
    if (!opened) return;
    try {
      if (JSON.parse(readFileSync(this.file, "utf8")).token === opened.token) rmSync(this.file, { force: true });
    } catch {}
    const closed = new Promise((done) => opened.server.close(() => done()));
    opened.server.closeAllConnections();
    await closed;
  }

  async serve(request, response, opened) {
    const reply = (status, body) => {
      response.writeHead(status, { "content-type": "application/json; charset=utf-8", "cache-control": "no-store" });
      response.end(JSON.stringify(body));
    };
    try {
      if (request.method !== "POST" || request.url !== DEV_CONSOLE_PATH) throw refused("no-method", `only POST ${DEV_CONSOLE_PATH}`, 404);
      if (request.headers.host !== `${LOOPBACK}:${opened.port}`) throw refused("forbidden", `the development console answers only ${LOOPBACK}`, 403);
      const given = String(request.headers.authorization ?? "").replace(/^Bearer /, "");
      if (!sameToken(given, opened.token)) throw refused("bad-token", `wrong token: read it from ${DEV_LOG_DIR}/${DEV_CONSOLE_FILE}`, 401);
      if (!String(request.headers["content-type"] ?? "").startsWith("application/json")) throw refused("bad-params", "send JSON", 415);
      reply(200, JSON.parse(JSON.stringify(await this.answer(await bodyOf(request)))));
    } catch (error) {
      reply(error?.status ?? 500, { error: failure(error) });
    }
  }

  async answer(body) {
    if (!isObject(body) || typeof body.op !== "string") throw refused("bad-params", "a request is { op, plugin, … }", 400);
    if (body.op === "inspect") return this.inspect(body);
    const plugin = body.plugin;
    if (typeof plugin !== "string" || !this.devLog.isDev(plugin)) {
      throw refused("not-dev", `${String(plugin)} is not a development plugin (source: dev) in this Fuyu: call, emit and trigger only reach plugins that fuyu-plugin dev registered`, 403);
    }
    if (body.op === "call") return this.call(plugin, body);
    if (body.op === "emit") return this.emit(plugin, body);
    if (body.op === "press") return this.press(plugin, body);
    if (body.op === "listening") return this.listening(plugin);
    throw refused("no-method", `no operation ${body.op}; there are call, emit, press, listening and inspect`, 400);
  }

  inspect({ plugin, port = INSPECTOR_PORT } = {}) {
    if (this.devLog.devIds().length === 0) {
      throw refused("not-dev", "the inspector opens only while a development plugin (source: dev) is registered", 403);
    }
    if (plugin !== undefined && (typeof plugin !== "string" || !this.devLog.isDev(plugin))) {
      throw refused("not-dev", `${String(plugin)} is not a development plugin (source: dev) in this Fuyu`, 403);
    }
    if (!Number.isInteger(port) || port < 0 || port > 65535) {
      throw refused("bad-params", "port must be a whole number from 0 to 65535", 400);
    }
    const existing = inspector.url();
    if (existing) {
      return { pid: process.pid, node: process.versions.node, port: Number(new URL(existing).port) || port, url: existing, alreadyOpen: true };
    }
    try {
      inspector.open(port, LOOPBACK, false);
    } catch (error) {
      if (error?.code === "ERR_INSPECTOR_NOT_AVAILABLE") {
        throw refused(
          "inspector-unavailable",
          "the plugin host was started without --allow-inspector; restart the plugin host or Fuyu now that a dev plugin is registered, or launch Fuyu with FUYU_PLUGIN_INSPECT=1",
          409,
        );
      }
      throw refused(error?.code ?? "inspect-failed", String(error?.message ?? error), 500);
    }
    const url = inspector.url();
    if (!url) throw refused("inspect-failed", "the Node inspector did not report a listening URL", 500);
    return { pid: process.pid, node: process.versions.node, port: Number(new URL(url).port) || port, url, alreadyOpen: false };
  }

  async call(plugin, { service, method, params, timeoutMs }) {
    checkName("a service name", service, SERVICE_NAME, '"timers/v1"');
    checkName("a method name", method, MEMBER_NAME, '"list"');
    const start = performance.now();
    const ms = () => Math.round((performance.now() - start) * 10) / 10;
    try {
      this.services.allowed?.({ plugin }, service);
      const options = Number.isInteger(timeoutMs) && timeoutMs > 0 ? { via: "console", timeoutMs } : { via: "console" };
      const result = await this.services.invoke(service, method, params, { plugin }, options);
      return { ok: true, result: JSON.parse(JSON.stringify(result ?? null)), ms: ms() };
    } catch (error) {
      return { ok: false, error: failure(error), ms: ms() };
    }
  }

  emit(plugin, { service, event, data }) {
    checkName("a service name", service, SERVICE_NAME, '"timers/v1"');
    checkName("an event name", event, MEMBER_NAME, '"changed"');
    const listening = this.listening(plugin);
    const delivered = listening.services.filter((entry) => entry.service === service && entry.event === event).reduce((sum, entry) => sum + entry.count, 0);
    if (delivered > 0) this.services.root.emit({ [Context.filter]: (ctx) => pluginId(ctx) === plugin }, eventKey(service, event), data ?? null);
    return { delivered, listening };
  }

  press(plugin, { id, button }) {
    if (typeof id !== "string" || !id || typeof button !== "string" || !button) throw refused("bad-params", "press needs { id, button }: the activity and the button the user pressed", 400);
    if (!this.activities) throw refused("not-ready", "this plugin host has no activities", 409);
    const listening = this.listening(plugin);
    if (listening.activities > 0) this.activities.deliver({ plugin, id, button });
    return { delivered: listening.activities, listening };
  }

  listening(plugin) {
    const counts = new Map();
    for (const [service, entries] of this.services.listening) {
      for (const { ctx, event } of entries) {
        if (pluginId(ctx) !== plugin) continue;
        const key = `${service} ${event}`;
        counts.set(key, (counts.get(key) ?? 0) + 1);
      }
    }
    const services = [...counts].map(([key, count]) => ({ service: key.split(" ")[0], event: key.split(" ")[1], count })).sort((a, b) => `${a.service} ${a.event}`.localeCompare(`${b.service} ${b.event}`));
    return { services, activities: this.activities?.listeners?.get(plugin)?.size ?? 0 };
  }
}
