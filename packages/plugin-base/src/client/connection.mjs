import { CLOSE, WINDOW_PROTOCOL } from "../protocol.mjs";

const RETRY_MS = [0, 100, 250, 500, 1000, 2000];
const READY_MS = 5000;
const FATAL = new Set([CLOSE.badProtocol]);

export const ERROR_PLUGIN = Symbol.for("fuyu.error-plugin");

export function tagPluginError(error, plugin) {
  if (error && typeof error === "object" && typeof plugin === "string" && plugin && !error[ERROR_PLUGIN]) {
    error[ERROR_PLUGIN] = plugin;
  }
  return error;
}

function captureCallFrames() {
  const raw = new Error().stack;
  if (typeof raw !== "string") return "";
  return raw
    .split("\n")
    .slice(1)
    .filter((line) => !line.includes("captureCallFrames"))
    .join("\n");
}

function applyErrorStacks(error, callFrames, data) {
  const devStack = typeof data?.__devStack === "string" && data.__devStack ? data.__devStack : "";
  if (!callFrames && !devStack) return error;
  const parts = [`${error.name}: ${error.message}`];
  if (callFrames) parts.push(callFrames);
  if (devStack) parts.push("--- host stack ---", devStack);
  error.stack = parts.join("\n");
  return error;
}

export class HostCallError extends Error {
  constructor(code, message, data) {
    super(message);
    this.name = "HostCallError";
    this.code = code;
    this.data = data;
    if (typeof data?.__devStack === "string" && data.__devStack) {
      const base = typeof this.stack === "string" ? this.stack : `${this.name}: ${this.message}`;
      this.stack = `${base}\n--- host stack ---\n${data.__devStack}`;
    }
  }
}

export function connectHost({ resolve, window, surface, onSnapshot, onEvent, onState, open = (url) => new WebSocket(url), retryMs = RETRY_MS, callTimeoutMs = 10000 }) {
  let socket = null;
  let state = "connecting";
  let seq = 0;
  let attempt = 0;
  let next = 0;
  let stopped = false;
  let retryTimer = null;
  const waiting = new Map();
  const openers = new Set();

  const settleOpeners = (opened) => {
    for (const settle of [...openers]) settle(opened);
  };

  const setState = (value, detail) => {
    state = value;
    onState?.(value, detail);
    if (value === "failed" || value === "closed") settleOpeners(false);
  };

  const failWaiting = (reason) => {
    for (const pending of waiting.values()) {
      clearTimeout(pending.timer);
      const error = applyErrorStacks(new HostCallError("peer-gone", `the plugin host is gone: ${reason}`), pending.callFrames);
      tagPluginError(error, pending.plugin);
      pending.reject(error);
    }
    waiting.clear();
  };

  const schedule = (reason) => {
    if (stopped) return;
    setState("reconnecting", reason);
    const delay = retryMs[Math.min(attempt, retryMs.length - 1)];
    attempt += 1;
    retryTimer = setTimeout(dial, delay);
  };

  const receive = (message) => {
    if (message.type === "welcome" || message.type === "snapshot") {
      seq = message.seq;
      attempt = 0;
      const fresh = message.type === "welcome";
      if (fresh) state = "open";
      onSnapshot?.(message.snapshot, { seq, fresh });
      if (fresh) {
        onState?.("open");
        settleOpeners(true);
      }
    } else if (message.type === "event") {
      if (message.seq !== seq + 1) {
        socket.send(JSON.stringify({ type: "snapshot" }));
        return;
      }
      seq = message.seq;
      onEvent?.(message.name, message.data);
    } else if (message.type === "result") {
      const pending = waiting.get(message.id);
      if (!pending) return;
      waiting.delete(message.id);
      clearTimeout(pending.timer);
      if (message.error) {
        const error = applyErrorStacks(new HostCallError(message.error.code, message.error.message, message.error.data), pending.callFrames, message.error.data);
        tagPluginError(error, pending.plugin);
        pending.reject(error);
      } else {
        pending.resolve(message.result);
      }
    } else if (message.type === "progress") {
      const pending = waiting.get(message.id);
      if (!pending?.onProgress) return;
      try {
        pending.onProgress(message.data);
      } catch (error) {
        queueMicrotask(() => {
          throw error;
        });
      }
    }
  };

  async function dial() {
    if (stopped) return;
    setState("connecting");
    let target;
    try {
      target = await resolve();
    } catch (error) {
      return schedule(`could not find the host: ${error?.message ?? error}`);
    }
    if (stopped) return;
    if (!target) return schedule("the host is not running");
    let current;
    try {
      current = open(`ws://127.0.0.1:${target.port}/`);
    } catch (error) {
      return schedule(String(error?.message ?? error));
    }
    socket = current;
    current.addEventListener("error", () => {});
    current.addEventListener("open", () => {
      current.send(JSON.stringify({ type: "hello", token: target.token, protocol: WINDOW_PROTOCOL, window, surface }));
    });
    current.addEventListener("message", (event) => {
      if (socket !== current) return;
      try {
        receive(JSON.parse(String(event.data)));
      } catch {
        current.close();
      }
    });
    current.addEventListener("close", (event) => {
      if (socket !== current) return;
      socket = null;
      const reason = event.reason || `closed with ${event.code}`;
      failWaiting(reason);
      if (FATAL.has(event.code)) {
        stopped = true;
        setState("failed", reason);
        return;
      }
      schedule(reason);
    });
  }

  void dial();

  return {
    get state() {
      return state;
    },
    call(method, params, { timeoutMs = callTimeoutMs, onProgress, plugin } = {}) {
      const callFrames = captureCallFrames();
      const callerPlugin = typeof plugin === "string" && plugin ? plugin : (method === "plugin.call" && typeof params?.plugin === "string" && params.plugin ? params.plugin : null);
      if (state !== "open" || !socket) {
        const error = applyErrorStacks(new HostCallError("peer-gone", "the plugin host is not connected"), callFrames);
        return Promise.reject(tagPluginError(error, callerPlugin));
      }
      const id = ++next;
      return new Promise((resolve, reject) => {
        const timer = setTimeout(() => {
          waiting.delete(id);
          const error = applyErrorStacks(new HostCallError("timeout", `${method} got no answer in ${timeoutMs} ms`), callFrames);
          reject(tagPluginError(error, callerPlugin));
        }, timeoutMs);
        waiting.set(id, { resolve, reject, timer, onProgress: typeof onProgress === "function" ? onProgress : null, callFrames, plugin: callerPlugin });
        socket.send(JSON.stringify({ type: "call", id, method, params }));
      });
    },
    ready(timeoutMs = READY_MS) {
      if (state === "open") return Promise.resolve(true);
      if (state === "failed" || state === "closed") return Promise.resolve(false);
      return new Promise((resolve) => {
        const settle = (opened) => {
          clearTimeout(timer);
          openers.delete(settle);
          resolve(opened);
        };
        const timer = setTimeout(() => settle(false), timeoutMs);
        openers.add(settle);
      });
    },
    close() {
      stopped = true;
      clearTimeout(retryTimer);
      failWaiting("closed by the window");
      socket?.close();
      socket = null;
      setState("closed");
    },
  };
}
