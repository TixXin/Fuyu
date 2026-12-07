import { createInterface } from "node:readline";

export const MCP_PROTOCOL_VERSION = "2025-06-18";
export const BAD_PARAMS = -32602;
const RESULT = Symbol("mcp tool result");

export function badParams(message) {
  return Object.assign(new Error(message), { code: BAD_PARAMS });
}

export function toolResult(content, { isError = false } = {}) {
  return { [RESULT]: true, content, isError };
}

export function textOf(value) {
  return { type: "text", text: typeof value === "string" ? value : JSON.stringify(value ?? null, null, 2) };
}

function shaped(value) {
  if (!value?.[RESULT]) return { content: [textOf(value)] };
  return value.isError ? { content: value.content, isError: true } : { content: value.content };
}

export function mcpServer({ name, version, tools, call, instructions }) {
  return async (message) => {
    const { id, method, params = {} } = message ?? {};
    if (id === undefined || id === null) return null;
    const reply = (result) => ({ jsonrpc: "2.0", id, result });
    switch (method) {
      case "initialize": {
        const text = typeof instructions === "function" ? instructions() : instructions;
        return reply({
          protocolVersion: typeof params.protocolVersion === "string" ? params.protocolVersion : MCP_PROTOCOL_VERSION,
          capabilities: { tools: {} },
          serverInfo: { name, version },
          ...(text ? { instructions: text } : {}),
        });
      }
      case "ping":
        return reply({});
      case "tools/list":
        return reply({ tools });
      case "tools/call":
        try {
          return reply(shaped(await call(params.name, params.arguments ?? {})));
        } catch (error) {
          if (error?.code === BAD_PARAMS) return { jsonrpc: "2.0", id, error: { code: BAD_PARAMS, message: error.message } };
          return reply({ content: [textOf(error instanceof Error ? error.message : String(error))], isError: true });
        }
      default:
        return { jsonrpc: "2.0", id, error: { code: -32601, message: `Method not found: ${method}` } };
    }
  };
}

export async function serveStdio(handle, { input = process.stdin, output = process.stdout } = {}) {
  const lines = createInterface({ input });
  for await (const line of lines) {
    if (!line.trim()) continue;
    let message;
    try {
      message = JSON.parse(line);
    } catch {
      output.write(`${JSON.stringify({ jsonrpc: "2.0", id: null, error: { code: -32700, message: "Parse error" } })}\n`);
      continue;
    }
    const answer = await handle(message);
    if (answer) output.write(`${JSON.stringify(answer)}\n`);
  }
  return 0;
}
