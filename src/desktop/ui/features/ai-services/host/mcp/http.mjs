import { mcpError } from "./session.mjs";

const CLOSE_TIMEOUT_MS = 3000;

export function parseSse(onEvent) {
  let buffer = "";
  let data = [];
  let event = "";
  const dispatch = () => {
    if (data.length) onEvent({ event: event || "message", data: data.join("\n") });
    data = [];
    event = "";
  };
  return (chunk, done = false) => {
    buffer += chunk;
    if (done && buffer && !/[\r\n]$/.test(buffer)) buffer += "\n";
    let at;
    while ((at = buffer.search(/\r\n|\r|\n/)) >= 0) {
      if (!done && at === buffer.length - 1 && buffer[at] === "\r") break;
      const line = buffer.slice(0, at);
      buffer = buffer.slice(at + (buffer.startsWith("\r\n", at) ? 2 : 1));
      if (line === "") dispatch();
      else if (line.startsWith(":")) continue;
      else {
        const colon = line.indexOf(":");
        const field = colon < 0 ? line : line.slice(0, colon);
        const value = colon < 0 ? "" : line.slice(colon + 1).replace(/^ /, "");
        if (field === "data") data.push(value);
        else if (field === "event") event = value;
      }
    }
    if (done) dispatch();
  };
}

function refused(status) {
  if (status === 401 || status === 403) return mcpError("connect-failed", `the MCP server refused the credentials (HTTP ${status}); check the headers in settings`);
  return mcpError("connect-failed", `the MCP server answered HTTP ${status}`);
}

export function httpTransport(spec, { fetch = globalThis.fetch } = {}) {
  const controllers = new Set();
  const transport = { onMessage: null, onClose: null, onUnanswered: null, protocolVersion: null, sessionId: null };
  let closed = false;
  const headers = () => ({
    ...(spec.headers ?? {}),
    "content-type": "application/json",
    accept: "application/json, text/event-stream",
    ...(transport.sessionId ? { "mcp-session-id": transport.sessionId } : {}),
    ...(transport.protocolVersion ? { "mcp-protocol-version": transport.protocolVersion } : {}),
  });
  const deliver = (text) => {
    let message;
    try {
      message = JSON.parse(text);
    } catch {
      return null;
    }
    transport.onMessage?.(message);
    return message;
  };
  const readStream = async (response, id) => {
    let answered = false;
    const feed = parseSse(({ event, data }) => {
      if (event !== "message") return;
      const message = deliver(data);
      if (id !== undefined && message?.id === id && message.method === undefined) answered = true;
    });
    const decoder = new TextDecoder();
    try {
      for await (const chunk of response.body) feed(decoder.decode(chunk, { stream: true }));
      feed(decoder.decode(), true);
    } catch (error) {
      if (id !== undefined && !answered) transport.onUnanswered?.(id, mcpError("connect-failed", `the MCP server's stream broke: ${error?.message ?? error}`));
      return;
    }
    if (id !== undefined && !answered) transport.onUnanswered?.(id, mcpError("mcp-error", "the MCP server ended the stream without an answer"));
  };
  transport.send = async (message) => {
    if (closed) throw mcpError("connect-failed", "the connection to the MCP server was closed");
    const controller = new AbortController();
    controllers.add(controller);
    let response;
    try {
      response = await fetch(spec.url, { method: "POST", headers: headers(), body: JSON.stringify(message), signal: controller.signal, redirect: "error" });
    } catch (error) {
      controllers.delete(controller);
      throw mcpError("connect-failed", `could not reach the MCP server: ${error?.cause?.message ?? error?.message ?? error}`);
    }
    const session = response.headers.get("mcp-session-id");
    if (session && message.method === "initialize") transport.sessionId = session;
    if (response.status === 404 && transport.sessionId && message.method !== "initialize") {
      controllers.delete(controller);
      const error = mcpError("connect-failed", "the MCP server forgot this session");
      transport.onClose?.(error);
      throw error;
    }
    if (!response.ok) {
      controllers.delete(controller);
      void response.body?.cancel?.().catch?.(() => undefined);
      throw refused(response.status);
    }
    const type = (response.headers.get("content-type") ?? "").toLowerCase();
    if (response.status === 202 || !response.body) {
      controllers.delete(controller);
      return;
    }
    if (type.includes("text/event-stream")) {
      void readStream(response, message.id).finally(() => controllers.delete(controller));
      return;
    }
    const text = await response.text().finally(() => controllers.delete(controller));
    if (text.trim() && !deliver(text) && message.id !== undefined) throw mcpError("mcp-error", "the MCP server answered with something that is not JSON");
  };
  transport.close = async () => {
    if (closed) return;
    closed = true;
    for (const controller of controllers) controller.abort();
    controllers.clear();
    if (!transport.sessionId) return;
    const stop = new AbortController();
    const timer = setTimeout(() => stop.abort(), CLOSE_TIMEOUT_MS);
    timer.unref?.();
    await fetch(spec.url, { method: "DELETE", headers: headers(), signal: stop.signal, redirect: "error" })
      .catch(() => undefined)
      .finally(() => clearTimeout(timer));
  };
  return transport;
}
