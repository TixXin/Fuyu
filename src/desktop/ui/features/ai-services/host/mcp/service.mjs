import { mcpClientV1 } from "@fuyu/plugin-services";
import { httpTransport } from "./http.mjs";
import { McpPool } from "./pool.mjs";
import { McpSession, mcpError } from "./session.mjs";
import { stdioTransport } from "./stdio.mjs";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");
const PEER_WINDOW = "peer";
const PERMISSION = "mcp:client";
const LIST_TIMEOUT_MS = 20_000;
const CALL_TIMEOUT_MS = 290_000;
const MAX_NAME = 128;
export const CHANGED_EVENT = "mcpClient.changed";

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

export function lookupCaller(ctx, caller) {
  const pluginId = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
  const entry = pluginId && ctx.loader ? [...ctx.loader.entries()].find((item) => item.options?.id === pluginId) : null;
  const restricted = caller?.window === PEER_WINDOW || entry?.options?.[TIER] === "restricted";
  const meta = entry?.options?.[SOURCE] ?? null;
  const declared = Array.isArray(meta?.declared?.permissions) ? meta.declared.permissions : Array.isArray(entry?.options?.permissions) ? entry.options.permissions : [];
  return { pluginId, restricted, declared: declared.includes(PERMISSION) };
}

export function requireCaller(ctx, caller, method) {
  const info = lookupCaller(ctx, caller);
  if (!info.pluginId) throw mcpError("forbidden", `mcp.client/v1 ${method} is only for plugins`);
  if (info.restricted) throw mcpError("forbidden", "a plugin installed by hand or not trusted cannot use mcp.client/v1; install it from the market or trust it on the plugins page");
  if (!info.declared) throw mcpError("permission-undeclared", `mcp.client/v1 ${method} requires "${PERMISSION}" in fuyu.permissions`);
  return info;
}

export function normalizeCall(params) {
  if (!isObject(params) || typeof params.server !== "string" || !params.server || typeof params.tool !== "string" || !params.tool || params.tool.length > MAX_NAME) {
    throw mcpError("bad-params", "mcp.client/v1 call needs { server, tool, arguments? }");
  }
  if (params.arguments !== undefined && !isObject(params.arguments)) throw mcpError("bad-params", "mcp.client/v1 call: arguments must be an object");
  return { server: params.server, tool: params.tool, arguments: params.arguments ?? {} };
}

export function openSession(spec, { version = "0.0.0", transports = { stdio: stdioTransport, http: httpTransport } } = {}) {
  const make = spec.transport === "http" ? transports.http : transports.stdio;
  const session = new McpSession(make(spec));
  return session.start().then(
    () => session,
    async (error) => {
      await session.close().catch(() => undefined);
      throw error?.code ? error : mcpError("connect-failed", String(error?.message ?? error));
    },
  );
}

function asServiceError(error) {
  if (error?.code === "timeout" || error?.code === "canceled" || error?.code === "mcp-error" || error?.code === "connect-failed" || error?.code === "not-granted") return error;
  return mcpError("connect-failed", String(error?.message ?? error));
}

export function createMcpClient(ctx, { version, open } = {}) {
  const rust = (method, params, options) => ctx.rust.call(`mcpClient.${method}`, params, options);
  const opener = open ?? ((serverId, pluginId) => rust("connect", { pluginId, restricted: false, server: serverId }).then((spec) => openSession(spec, { version })));
  const pool = new McpPool({ open: opener });
  const record = (pluginId, server, tool, outcome) => void rust("record", { pluginId, server, tool, outcome }).catch(() => undefined);
  const allowed = async (info) => {
    const result = await rust("servers", { pluginId: info.pluginId, restricted: info.restricted });
    return Array.isArray(result?.servers) ? result.servers : [];
  };

  const servers = async (params, caller) => {
    const info = requireCaller(ctx, caller, "servers");
    const list = await allowed(info);
    if (isObject(params) && params.tools === false) return { servers: list.map((server) => ({ ...server, tools: [] })) };
    const withTools = await Promise.all(
      list.map(async (server) => {
        try {
          const tools = await pool.use(server.id, info.pluginId, (session) => withTimeout(session.listTools(), LIST_TIMEOUT_MS, server.name));
          return { ...server, tools };
        } catch (error) {
          const failure = asServiceError(error);
          return { ...server, tools: [], error: { code: failure.code, message: failure.message } };
        }
      }),
    );
    return { servers: withTools };
  };

  const call = async (params, caller) => {
    const info = requireCaller(ctx, caller, "call");
    const request = normalizeCall(params);
    const list = await allowed(info);
    if (!list.some((server) => server.id === request.server)) {
      record(info.pluginId, request.server, request.tool, "denied");
      throw mcpError("not-granted", `the user has not switched the MCP server ${request.server} on for this plugin`);
    }
    const onProgress = typeof caller?.progress === "function" ? (data) => caller.progress(data) : undefined;
    try {
      const result = await pool.use(request.server, info.pluginId, (session) => session.callTool(request.tool, request.arguments, { onProgress, timeoutMs: CALL_TIMEOUT_MS }));
      record(info.pluginId, request.server, request.tool, result.isError ? "toolError" : "succeeded");
      return result;
    } catch (error) {
      record(info.pluginId, request.server, request.tool, "failed");
      throw asServiceError(error);
    }
  };

  return { pool, servers, call };
}

function withTimeout(promise, ms, name) {
  let timer;
  const limit = new Promise((_, reject) => {
    timer = setTimeout(() => reject(mcpError("timeout", `${name} did not list its tools within ${ms} ms`)), ms);
    timer.unref?.();
  });
  return Promise.race([promise, limit]).finally(() => clearTimeout(timer));
}

export function provideMcpClientService(ctx, options = {}) {
  const client = createMcpClient(ctx, options);
  const provider = ctx.services.provide(mcpClientV1, { servers: client.servers, call: client.call });
  ctx.rust.on(CHANGED_EVENT, () => {
    void client.pool.closeAll();
    provider.emit("changed", {});
  });
  ctx.effect(() => () => void client.pool.closeAll(), "mcp.client.pool");
  return provider;
}
