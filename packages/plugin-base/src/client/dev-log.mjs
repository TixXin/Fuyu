import { ERROR_PLUGIN } from "./connection.mjs";

export const DEV_LOG_METHOD = "devlog.write";
export const DEV_PATH_PREFIX = "dev/";
export const DEV_LOG_TEXT_LIMIT = 8000;
export const DEV_LOG_BATCH = 100;
const FLUSH_MS = 250;
const STACK_LIMIT = 50;
const CONSOLE = { log: "info", info: "info", debug: "debug", trace: "debug", warn: "warn", error: "error" };

export function isDevEntry(entry) {
  return typeof entry?.path === "string" && entry.path.startsWith(DEV_PATH_PREFIX);
}

function describe(value) {
  if (value instanceof Error) return value.stack ?? `${value.name}: ${value.message}`;
  if (typeof value === "string") return value;
  if (value === null || typeof value !== "object") return String(value);
  try {
    return JSON.stringify(value);
  } catch {
    return String(value);
  }
}

export function formatArgs(args) {
  return args.map(describe).join(" ").slice(0, DEV_LOG_TEXT_LIMIT);
}

function captureStack() {
  const limit = Error.stackTraceLimit;
  try {
    Error.stackTraceLimit = STACK_LIMIT;
    return new Error().stack ?? "";
  } catch {
    return "";
  } finally {
    Error.stackTraceLimit = limit;
  }
}

export function createDevLog({ base, send, scope = globalThis, consoleObject = globalThis.console, flushMs = FLUSH_MS }) {
  const roots = new Map();
  let queue = [];
  let dropped = new Map();
  let timer = null;
  let original = null;
  let busy = false;

  const owner = (where, source = null) => {
    const tagged = source && typeof source === "object" ? source[ERROR_PLUGIN] : null;
    if (typeof tagged === "string" && roots.has(tagged)) return tagged;
    for (const [plugin, { prefix }] of roots) if (where.includes(prefix)) return plugin;
    return null;
  };

  const flush = () => {
    timer = null;
    const batch = queue;
    const lost = dropped;
    queue = [];
    dropped = new Map();
    const byPlugin = new Map();
    for (const { plugin, record } of batch) {
      if (!byPlugin.has(plugin)) byPlugin.set(plugin, []);
      byPlugin.get(plugin).push(record);
    }
    for (const [plugin, count] of lost) {
      if (!byPlugin.has(plugin)) byPlugin.set(plugin, []);
      byPlugin.get(plugin).push({ level: "warn", source: "console", text: `dropped ${count} more lines from this window` });
    }
    for (const [plugin, records] of byPlugin) {
      try {
        Promise.resolve(send(plugin, records)).catch(() => undefined);
      } catch {}
    }
  };

  const push = (plugin, record) => {
    if (!roots.has(plugin)) return;
    if (queue.length >= DEV_LOG_BATCH) {
      dropped.set(plugin, (dropped.get(plugin) ?? 0) + 1);
    } else {
      queue.push({ plugin, record: { ...record, text: String(record.text ?? "").slice(0, DEV_LOG_TEXT_LIMIT) } });
    }
    timer ??= setTimeout(flush, flushMs);
  };

  const guarded = (work) => {
    if (busy) return;
    busy = true;
    try {
      work();
    } catch {
    } finally {
      busy = false;
    }
  };

  const onConsole = (level, args) =>
    guarded(() => {
      const text = formatArgs(args);
      const tagged = args.find((arg) => arg && typeof arg === "object" && typeof arg[ERROR_PLUGIN] === "string") ?? null;
      const plugin = owner(`${captureStack()}\n${text}`, tagged);
      if (plugin) push(plugin, { level, source: "console", text });
    });

  const onError = (event) =>
    guarded(() => {
      const error = event?.error;
      const text = error instanceof Error ? describe(error) : `${event?.message ?? "error"}${event?.filename ? ` (${event.filename}:${event.lineno ?? 0}:${event.colno ?? 0})` : ""}`;
      const plugin = owner(`${text}\n${event?.filename ?? ""}`, error);
      if (plugin) push(plugin, { level: "error", source: "error", text });
    });

  const onRejection = (event) =>
    guarded(() => {
      const text = describe(event?.reason);
      const plugin = owner(text, event?.reason);
      if (plugin) push(plugin, { level: "error", source: "rejection", text: `unhandled rejection: ${text}` });
    });

  const install = () => {
    if (original || !consoleObject) return;
    original = {};
    for (const [method, level] of Object.entries(CONSOLE)) {
      const call = consoleObject[method];
      if (typeof call !== "function") continue;
      original[method] = call;
      consoleObject[method] = function (...args) {
        onConsole(level, args);
        return call.apply(this, args);
      };
    }
    scope?.addEventListener?.("error", onError);
    scope?.addEventListener?.("unhandledrejection", onRejection);
  };

  const uninstall = () => {
    if (!original) return;
    Object.assign(consoleObject, original);
    original = null;
    scope?.removeEventListener?.("error", onError);
    scope?.removeEventListener?.("unhandledrejection", onRejection);
  };

  return {
    track(entry) {
      if (!isDevEntry(entry) || typeof entry.plugin !== "string" || !entry.plugin) return;
      const current = roots.get(entry.plugin) ?? { prefix: `${base}/${DEV_PATH_PREFIX}${entry.plugin}/`, ids: new Set() };
      current.ids.add(entry.id);
      roots.set(entry.plugin, current);
      install();
    },
    untrack(id) {
      for (const [plugin, current] of roots) {
        if (!current.ids.delete(id) || current.ids.size > 0) continue;
        roots.delete(plugin);
      }
      if (roots.size === 0) uninstall();
    },
    report(entry, record) {
      if (isDevEntry(entry)) push(entry.plugin, record);
    },
    flush() {
      if (timer) clearTimeout(timer);
      flush();
    },
    tracked: () => [...roots.keys()],
  };
}
