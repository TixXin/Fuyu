import { pluginId } from "../host/clients.mjs";
import { installInjectableAccessor } from "../host/owner.mjs";
import { serviceError } from "../host/services.mjs";
import { displayNameOf } from "./activities.mjs";

export const MCP_TOOLS_LIST = "mcpToolsList";
export const MCP_TOOL_CALL = "mcpToolCall";
export const MCP_TOOL_NAME = /^[a-z][a-z0-9_]{0,39}$/;
export const MCP_TOOLS_PER_PLUGIN = 16;
export const MCP_RESULT_MAX = 100_000;
const TITLE_MAX = 80;
const DESCRIPTION_MAX = 1000;
const SCHEMA_MAX = 16_000;

const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);

function titleOf(title, name) {
  if (title === undefined || title === null) return { "zh-CN": name, en: name };
  if (typeof title === "string" && title.trim() !== "") return { "zh-CN": title.trim().slice(0, TITLE_MAX), en: title.trim().slice(0, TITLE_MAX) };
  if (isObject(title)) {
    const zh = typeof title["zh-CN"] === "string" ? title["zh-CN"].trim().slice(0, TITLE_MAX) : "";
    const en = typeof title.en === "string" ? title.en.trim().slice(0, TITLE_MAX) : "";
    if (zh || en) return { "zh-CN": zh || en, en: en || zh };
  }
  throw new TypeError(`ctx.mcp.tool(${name}): title must be a string or { "zh-CN", en }`);
}

function schemaOf(schema, name) {
  if (schema === undefined || schema === null) return { type: "object", properties: {} };
  if (!isObject(schema) || schema.type !== "object") throw new TypeError(`ctx.mcp.tool(${name}): inputSchema must be a JSON Schema with type "object"`);
  let text;
  try {
    text = JSON.stringify(schema);
  } catch {
    throw new TypeError(`ctx.mcp.tool(${name}): inputSchema must be plain JSON`);
  }
  if (text.length > SCHEMA_MAX) throw new TypeError(`ctx.mcp.tool(${name}): inputSchema is larger than ${SCHEMA_MAX} characters`);
  return JSON.parse(text);
}

export function toolSpec(name, meta) {
  if (typeof name !== "string" || !MCP_TOOL_NAME.test(name)) {
    throw new TypeError("ctx.mcp.tool needs a name of 1-40 lowercase letters, digits or '_', starting with a letter");
  }
  if (!isObject(meta)) throw new TypeError(`ctx.mcp.tool(${name}) needs { description }`);
  const description = typeof meta.description === "string" ? meta.description.trim() : "";
  if (description === "") throw new TypeError(`ctx.mcp.tool(${name}) needs a description that tells the agent when to use it`);
  return Object.freeze({
    name,
    title: titleOf(meta.title, name),
    description: description.slice(0, DESCRIPTION_MAX),
    inputSchema: schemaOf(meta.inputSchema, name),
    readOnly: meta.readOnly === true,
  });
}

export function resultText(value) {
  let text;
  if (typeof value === "string") text = value;
  else if (value === undefined || value === null) text = "Done.";
  else {
    try {
      text = JSON.stringify(value, null, 2) ?? String(value);
    } catch {
      text = String(value);
    }
  }
  return text.length > MCP_RESULT_MAX ? `${text.slice(0, MCP_RESULT_MAX)}\n[cut at ${MCP_RESULT_MAX} characters]` : text;
}

export class PluginMcpTools {
  constructor({ usage = null } = {}) {
    this.usage = usage;
    this.tools = new Map();
  }

  install(ctx) {
    const tools = this;
    const unaccess = installInjectableAccessor(ctx, "mcp", function () {
      const caller = this;
      return Object.freeze({
        tool: (name, meta, handler) => tools.register(caller, name, meta, handler),
      });
    });
    return () => void unaccess();
  }

  attach(rpc) {
    rpc.handle(MCP_TOOLS_LIST, () => this.list());
    rpc.handle(MCP_TOOL_CALL, (params) => this.call(params));
  }

  register(caller, name, meta, handler) {
    const spec = toolSpec(name, meta);
    if (typeof handler !== "function") throw new TypeError(`ctx.mcp.tool(${name}) needs a handler function`);
    const plugin = pluginId(caller);
    if (typeof plugin !== "string" || plugin === "") throw new TypeError(`ctx.mcp.tool(${name}) needs the id of the calling plugin`);
    const run = this.usage ? this.usage.wrap(plugin, handler, `ctx.mcp.tool(${name})`) : handler;
    return caller.effect(() => {
      let bucket = this.tools.get(plugin);
      if (!bucket) this.tools.set(plugin, (bucket = new Map()));
      if (bucket.has(name)) throw new Error(`MCP tool ${name} is already registered by ${plugin}`);
      if (bucket.size >= MCP_TOOLS_PER_PLUGIN) throw new Error(`${plugin} already has ${MCP_TOOLS_PER_PLUGIN} MCP tools`);
      bucket.set(name, { spec, run, caller });
      return () => {
        bucket.delete(name);
        if (bucket.size === 0 && this.tools.get(plugin) === bucket) this.tools.delete(plugin);
      };
    }, `ctx.mcp.tool(${name})`);
  }

  list() {
    const tools = [];
    for (const [plugin, bucket] of this.tools) {
      for (const { spec, caller } of bucket.values()) {
        tools.push({ plugin, pluginName: displayNameOf(caller) ?? plugin, ...spec });
      }
    }
    return { tools };
  }

  async call(params) {
    const plugin = params?.plugin;
    const name = params?.tool;
    if (typeof plugin !== "string" || typeof name !== "string") throw serviceError("bad-params", "mcpToolCall needs { plugin, tool, arguments }");
    const tool = this.tools.get(plugin)?.get(name);
    if (!tool) throw serviceError("not-found", `${plugin} has no MCP tool called ${name} right now`);
    const args = isObject(params.arguments) ? params.arguments : {};
    try {
      return { text: resultText(await tool.run(args)) };
    } catch (error) {
      throw serviceError("failed", String(error?.message ?? error));
    }
  }
}
