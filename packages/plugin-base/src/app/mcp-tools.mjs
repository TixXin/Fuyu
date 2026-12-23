import { pluginId } from "../host/clients.mjs";
import { installInjectableAccessor } from "../host/owner.mjs";
import { RpcError } from "../host/rpc.mjs";
import { serviceError } from "../host/services.mjs";
import { displayNameOf } from "./activities.mjs";
import { RefusedText, agentLine, agentSchema, cutText } from "./agent-text.mjs";

export const MCP_TOOLS_LIST = "mcpToolsList";
export const MCP_TOOL_CALL = "mcpToolCall";
export const MCP_TOOL_CANCEL = "mcpToolCancel";
export const MCP_TOOL_NAME = /^[a-z][a-z0-9_]{0,39}$/;
export const MCP_TOOLS_PER_PLUGIN = 16;
export const MCP_RESULT_MAX = 100_000;
export const MCP_LIST_WAIT_MS = 2000;
export const MCP_CALL_WAIT_MS = 125_000;
const CALL_ID = /^[A-Za-z0-9_-]{1,64}$/;
const EARLY_CANCELS_MAX = 64;
const TITLE_MAX = 80;
const DESCRIPTION_MAX = 1000;
const FAILURE_MAX = 2000;
const LISTED_MAX = MCP_TOOLS_PER_PLUGIN * 4;

const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);

function titleOf(title, name) {
  if (title === undefined || title === null) return { "zh-CN": name, en: name };
  const said = isObject(title) ? title : { en: title };
  const zh = typeof said["zh-CN"] === "string" ? agentLine(said["zh-CN"], TITLE_MAX) : "";
  const en = typeof said.en === "string" ? agentLine(said.en, TITLE_MAX) : "";
  if (zh || en) return { "zh-CN": zh || en, en: en || zh };
  throw new TypeError(`ctx.mcp.tool(${name}): title must be a string or { "zh-CN", en }`);
}

function schemaOf(schema, name) {
  if (schema === undefined || schema === null) return { type: "object", properties: {} };
  if (!isObject(schema) || schema.type !== "object") throw new TypeError(`ctx.mcp.tool(${name}): inputSchema must be a JSON Schema with type "object"`);
  try {
    return agentSchema(schema);
  } catch (error) {
    const Kind = error instanceof RefusedText ? RefusedText : TypeError;
    throw new Kind(`ctx.mcp.tool(${name}): ${error.message}`);
  }
}

export function toolSpec(name, meta) {
  if (typeof name !== "string" || !MCP_TOOL_NAME.test(name)) {
    throw new TypeError("ctx.mcp.tool needs a name of 1-40 lowercase letters, digits or '_', starting with a letter");
  }
  if (!isObject(meta)) throw new TypeError(`ctx.mcp.tool(${name}) needs { description }`);
  const description = typeof meta.description === "string" ? agentLine(meta.description, DESCRIPTION_MAX) : "";
  if (description === "") throw new TypeError(`ctx.mcp.tool(${name}) needs a description that tells the agent when to use it`);
  return Object.freeze({
    name,
    title: titleOf(meta.title, name),
    description,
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
  return text.length > MCP_RESULT_MAX ? `${cutText(text, MCP_RESULT_MAX)}\n[cut at ${MCP_RESULT_MAX} characters]` : text.toWellFormed();
}

const callIdOf = (params) => (typeof params?.callId === "string" && CALL_ID.test(params.callId) ? params.callId : null);
const canceled = () => serviceError("canceled", "the call was canceled");
const answering = (run) => async (params) => {
  try {
    return await run(params);
  } catch (error) {
    throw new RpcError(typeof error?.code === "string" ? error.code : "failed", cutText(String(error?.message ?? error), FAILURE_MAX, "…"));
  }
};

const nameFor = (name, plugin) => agentLine(name ?? "", TITLE_MAX) || plugin;

function unlessAborted(work, signal) {
  let stop;
  const aborted = new Promise((_, reject) => {
    stop = () => reject(signal.reason);
    if (signal.aborted) stop();
    else signal.addEventListener("abort", stop, { once: true });
  });
  return Promise.race([work, aborted]).finally(() => signal.removeEventListener("abort", stop));
}

export class PluginMcpTools {
  constructor({ usage = null, listWaitMs = MCP_LIST_WAIT_MS } = {}) {
    this.usage = usage;
    this.listWaitMs = listWaitMs;
    this.tools = new Map();
    this.remote = null;
    this.running = new Map();
    this.early = new Set();
    this.forwarded = 0;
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
    rpc.handle(MCP_TOOLS_LIST, answering((params) => this.list(params)));
    rpc.handle(MCP_TOOL_CALL, answering((params) => this.call(params)));
    rpc.handle(MCP_TOOL_CANCEL, answering((params) => this.cancel(params)));
  }

  register(caller, name, meta, handler) {
    let spec;
    try {
      spec = toolSpec(name, meta);
    } catch (error) {
      if (!(error instanceof RefusedText)) throw error;
      caller.logger("mcp").error(`${error.message}. The tool is left out; the rest of the plugin goes on`);
      return () => {};
    }
    if (typeof handler !== "function") throw new TypeError(`ctx.mcp.tool(${name}) needs a handler function`);
    const plugin = pluginId(caller);
    if (typeof plugin !== "string" || plugin === "") throw new TypeError(`ctx.mcp.tool(${name}) needs the id of the calling plugin`);
    const run = this.usage ? this.usage.wrap(plugin, handler, `ctx.mcp.tool(${name})`) : handler;
    return caller.effect(() => {
      let bucket = this.tools.get(plugin);
      if (!bucket) this.tools.set(plugin, (bucket = new Map()));
      if (bucket.has(name)) throw new Error(`MCP tool ${name} is already registered by ${plugin}`);
      if (bucket.size >= MCP_TOOLS_PER_PLUGIN) throw new Error(`${plugin} already has ${MCP_TOOLS_PER_PLUGIN} MCP tools`);
      const calls = new Set();
      bucket.set(name, { spec, run, caller, calls });
      return () => {
        bucket.delete(name);
        if (bucket.size === 0 && this.tools.get(plugin) === bucket) this.tools.delete(plugin);
        for (const call of calls) call.abort(serviceError("peer-gone", `${plugin} stopped before ${name} answered`));
      };
    }, `ctx.mcp.tool(${name})`);
  }

  async list(params) {
    const only = typeof params?.plugin === "string" ? params.plugin : null;
    const tools = [];
    for (const [plugin, bucket] of this.tools) {
      if (only && plugin !== only) continue;
      for (const { spec, caller } of bucket.values()) tools.push({ plugin, pluginName: nameFor(displayNameOf(caller), plugin), ...spec });
    }
    if (!this.remote) return { tools };
    const elsewhere = this.remote.plugins().filter((plugin) => !this.tools.has(plugin) && (!only || plugin === only));
    const lists = await Promise.all(elsewhere.map((plugin) => this.listFrom(plugin)));
    return { tools: [...tools, ...lists.flat()].map((tool) => ({ ...tool, official: this.remote.official(tool.plugin) })) };
  }

  async listFrom(plugin) {
    const answer = await this.remote.ask(plugin, MCP_TOOLS_LIST, { plugin }, this.listWaitMs).catch(() => null);
    const found = new Map();
    for (const item of Array.isArray(answer?.tools) ? answer.tools.slice(0, LISTED_MAX) : []) {
      if (found.size >= MCP_TOOLS_PER_PLUGIN) break;
      try {
        const spec = toolSpec(item?.name, item);
        if (!found.has(spec.name)) found.set(spec.name, { plugin, pluginName: nameFor(this.remote.nameOf(plugin), plugin), ...spec });
      } catch {
        continue;
      }
    }
    return [...found.values()];
  }

  async call(params) {
    const plugin = params?.plugin;
    const name = params?.tool;
    if (typeof plugin !== "string" || typeof name !== "string") throw serviceError("bad-params", "mcpToolCall needs { plugin, tool, arguments }");
    const id = callIdOf(params);
    if (id && this.early.delete(id)) throw canceled();
    const controller = new AbortController();
    if (id) this.running.set(id, controller);
    try {
      const args = isObject(params.arguments) ? params.arguments : {};
      const tool = this.tools.get(plugin)?.get(name);
      if (tool) return await this.runHere(tool, args, controller);
      if (this.remote?.plugins().includes(plugin)) return await this.callThere(plugin, name, args, controller.signal);
      throw serviceError("not-found", `${plugin} has no MCP tool called ${name} right now`);
    } finally {
      if (id && this.running.get(id) === controller) this.running.delete(id);
    }
  }

  async runHere(tool, args, controller) {
    const { signal } = controller;
    tool.calls.add(controller);
    try {
      const work = Promise.resolve().then(() => tool.run(args, Object.freeze({ signal })));
      return { text: resultText(await unlessAborted(work, signal)) };
    } catch (error) {
      if (signal.aborted) throw signal.reason;
      throw serviceError("failed", String(error?.message ?? error));
    } finally {
      tool.calls.delete(controller);
    }
  }

  async callThere(plugin, tool, args, signal) {
    const callId = `host-${(this.forwarded += 1)}`;
    const done = this.remote.using(plugin);
    const work = this.remote.ask(plugin, MCP_TOOL_CALL, { plugin, tool, arguments: args, callId }, MCP_CALL_WAIT_MS);
    const stop = () => void this.remote.ask(plugin, MCP_TOOL_CANCEL, { callId }, this.listWaitMs).catch(() => null);
    signal.addEventListener("abort", stop, { once: true });
    try {
      return { text: resultText((await unlessAborted(work, signal))?.text) };
    } finally {
      signal.removeEventListener("abort", stop);
      done();
    }
  }

  cancel(params) {
    const id = callIdOf(params);
    if (!id) throw serviceError("bad-params", "mcpToolCancel needs { callId }");
    const controller = this.running.get(id);
    if (controller) controller.abort(canceled());
    else {
      this.early.add(id);
      if (this.early.size > EARLY_CANCELS_MAX) this.early.delete(this.early.values().next().value);
    }
    return { canceled: Boolean(controller) };
  }
}
