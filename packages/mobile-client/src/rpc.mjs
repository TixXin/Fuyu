export const RPC_TIMEOUT_MS = 15_000;
const METHOD_PATTERN = /^[a-z][A-Za-z0-9]*(?:\.[a-z][A-Za-z0-9]*)*$/;

export class RpcError extends Error {
  constructor(code, message) {
    super(message);
    this.name = "RpcError";
    this.code = code;
  }
}

export function createRpcError(code, message) {
  return { code: String(code).slice(0, 64), message: String(message).slice(0, 512) };
}

export function isRequest(message) {
  return Boolean(message) && message.t === "req" && Number.isSafeInteger(message.id) && typeof message.m === "string" && METHOD_PATTERN.test(message.m);
}

export class RpcClient {
  constructor({ send, timeoutMs = RPC_TIMEOUT_MS, schedule = setTimeout, cancel = clearTimeout }) {
    this.send = send;
    this.timeoutMs = timeoutMs;
    this.schedule = (run, ms) => schedule(run, ms);
    this.cancel = (timer) => cancel(timer);
    this.nextId = 1;
    this.pending = new Map();
    this.listeners = new Map();
  }

  request(method, params = {}, { timeoutMs = this.timeoutMs } = {}) {
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      const timer = this.schedule(() => {
        this.pending.delete(id);
        reject(new RpcError("TIMEOUT", `${method} timed out`));
      }, timeoutMs);
      this.pending.set(id, { resolve, reject, timer });
      Promise.resolve(this.send({ t: "req", id, m: method, p: params })).catch((error) => {
        this.cancel(timer);
        this.pending.delete(id);
        reject(error);
      });
    });
  }

  on(event, listener) {
    const set = this.listeners.get(event) ?? new Set();
    set.add(listener);
    this.listeners.set(event, set);
    return () => set.delete(listener);
  }

  handle(message) {
    if (message?.t === "res") {
      const entry = this.pending.get(message.id);
      if (!entry) return;
      this.pending.delete(message.id);
      this.cancel(entry.timer);
      if (message.ok) entry.resolve(message.r);
      else entry.reject(new RpcError(message.e?.code ?? "FAILED", message.e?.message ?? "request failed"));
      return;
    }
    if (message?.t === "evt" && typeof message.n === "string") {
      for (const listener of this.listeners.get(message.n) ?? []) listener(message.d);
      for (const listener of this.listeners.get("*") ?? []) listener(message.n, message.d);
    }
  }

  failAll(error) {
    for (const [id, entry] of this.pending) {
      this.cancel(entry.timer);
      entry.reject(error);
      this.pending.delete(id);
    }
  }
}
