export const PROTOCOL_VERSION = "2025-06-18";
export const REQUEST_TIMEOUT_MS = 60_000;
const MAX_TOOL_PAGES = 10;

export function mcpError(code, message, data) {
  return Object.assign(new Error(message), { code, ...(data === undefined ? {} : { data }) });
}

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

export class McpSession {
  constructor(transport, { clientVersion = "0.0.0", requestTimeoutMs = REQUEST_TIMEOUT_MS } = {}) {
    this.transport = transport;
    this.clientVersion = clientVersion;
    this.requestTimeoutMs = requestTimeoutMs;
    this.nextId = 1;
    this.pending = new Map();
    this.progress = new Map();
    this.closed = null;
    this.tools = null;
    this.onToolsChanged = null;
    transport.onMessage = (message) => this.receive(message);
    transport.onUnanswered = (id, error) => this.pending.get(id)?.fail(error);
    transport.onClose = (error) => this.fail(error ?? mcpError("connect-failed", "the MCP server closed the connection"));
  }

  async start() {
    const result = await this.request("initialize", {
      protocolVersion: PROTOCOL_VERSION,
      capabilities: {},
      clientInfo: { name: "fuyu", version: this.clientVersion },
    });
    if (!isObject(result) || typeof result.protocolVersion !== "string") throw mcpError("mcp-error", "the MCP server answered initialize without a protocol version");
    this.transport.protocolVersion = result.protocolVersion;
    this.server = { info: isObject(result.serverInfo) ? result.serverInfo : null, capabilities: isObject(result.capabilities) ? result.capabilities : {} };
    await this.notify("notifications/initialized");
    return this.server;
  }

  notify(method, params) {
    if (this.closed) return Promise.reject(this.closed);
    return this.transport.send({ jsonrpc: "2.0", method, ...(params === undefined ? {} : { params }) });
  }

  request(method, params, { onProgress, signal, timeoutMs = this.requestTimeoutMs } = {}) {
    if (this.closed) return Promise.reject(this.closed);
    const id = this.nextId++;
    const withToken = typeof onProgress === "function" ? { ...(params ?? {}), _meta: { ...(params?._meta ?? {}), progressToken: id } } : params;
    return new Promise((resolve, reject) => {
      const entry = { resolve, reject, timer: null, abort: null };
      const stop = (error, tell) => {
        if (!this.pending.delete(id)) return;
        clearTimeout(entry.timer);
        this.progress.delete(id);
        if (entry.abort) signal?.removeEventListener("abort", entry.abort);
        if (tell) void this.notify("notifications/cancelled", { requestId: id, reason: error.message }).catch(() => undefined);
        reject(error);
      };
      entry.fail = (error) => stop(error, false);
      entry.finish = (value) => {
        if (!this.pending.delete(id)) return;
        clearTimeout(entry.timer);
        this.progress.delete(id);
        if (entry.abort) signal?.removeEventListener("abort", entry.abort);
        resolve(value);
      };
      this.pending.set(id, entry);
      if (typeof onProgress === "function") this.progress.set(id, onProgress);
      entry.timer = setTimeout(() => stop(mcpError("timeout", `the MCP server did not answer ${method} within ${timeoutMs} ms`), method !== "initialize"), timeoutMs);
      entry.timer.unref?.();
      if (signal) {
        if (signal.aborted) return stop(mcpError("canceled", `${method} was canceled`), method !== "initialize");
        entry.abort = () => stop(mcpError("canceled", `${method} was canceled`), method !== "initialize");
        signal.addEventListener("abort", entry.abort, { once: true });
      }
      this.transport.send({ jsonrpc: "2.0", id, method, ...(withToken === undefined ? {} : { params: withToken }) }).catch((error) => stop(error?.code ? error : mcpError("connect-failed", String(error?.message ?? error)), false));
    });
  }

  receive(message) {
    if (Array.isArray(message)) {
      for (const item of message) this.receive(item);
      return;
    }
    if (!isObject(message)) return;
    if (message.method !== undefined && message.id !== undefined) return this.answerServer(message);
    if (typeof message.method === "string") return this.notification(message);
    const entry = this.pending.get(message.id);
    if (!entry) return;
    if (isObject(message.error)) {
      const said = typeof message.error.message === "string" ? message.error.message : "the MCP server returned an error";
      entry.fail(mcpError("mcp-error", said, { rpcCode: message.error.code ?? null }));
    } else {
      entry.finish(message.result ?? null);
    }
  }

  notification(message) {
    if (message.method === "notifications/progress" && isObject(message.params)) {
      const listener = this.progress.get(message.params.progressToken);
      if (!listener || typeof message.params.progress !== "number") return;
      const { progress, total, message: said } = message.params;
      listener({ progress, ...(typeof total === "number" ? { total } : {}), ...(typeof said === "string" ? { message: said } : {}) });
    } else if (message.method === "notifications/tools/list_changed") {
      this.tools = null;
      this.onToolsChanged?.();
    }
  }

  answerServer(message) {
    const reply = message.method === "ping" ? { result: {} } : { error: { code: -32601, message: `Fuyu does not support ${String(message.method)}` } };
    void this.transport.send({ jsonrpc: "2.0", id: message.id, ...reply }).catch(() => undefined);
  }

  async listTools() {
    if (this.tools) return this.tools;
    const tools = [];
    let cursor;
    for (let page = 0; page < MAX_TOOL_PAGES; page += 1) {
      const result = await this.request("tools/list", cursor ? { cursor } : {});
      for (const tool of Array.isArray(result?.tools) ? result.tools : []) {
        if (!isObject(tool) || typeof tool.name !== "string") continue;
        tools.push({
          name: tool.name,
          ...(typeof tool.title === "string" ? { title: tool.title } : {}),
          ...(typeof tool.description === "string" ? { description: tool.description } : {}),
          inputSchema: isObject(tool.inputSchema) ? tool.inputSchema : { type: "object" },
        });
      }
      cursor = typeof result?.nextCursor === "string" && result.nextCursor ? result.nextCursor : null;
      if (!cursor) break;
    }
    this.tools = tools;
    return tools;
  }

  async callTool(name, args, options = {}) {
    const result = await this.request("tools/call", { name, arguments: args ?? {} }, options);
    const content = Array.isArray(result?.content) ? result.content.filter(isObject) : [];
    return {
      content,
      ...(isObject(result?.structuredContent) ? { structuredContent: result.structuredContent } : {}),
      ...(result?.isError === true ? { isError: true } : {}),
    };
  }

  fail(error) {
    if (this.closed) return;
    this.closed = error;
    for (const entry of [...this.pending.values()]) entry.fail(error);
    this.onClosed?.(error);
  }

  async close() {
    this.fail(mcpError("connect-failed", "the connection to the MCP server was closed"));
    await this.transport.close();
  }
}
