import type { ServiceDefinition } from "../define.mjs";

export type McpClientErrorCode = "forbidden" | "permission-undeclared" | "not-granted" | "bad-params" | "connect-failed" | "mcp-error" | "timeout" | "canceled";

export type McpTool = {
  name: string;
  title?: string;
  description?: string;
  /** The tool's JSON Schema for `arguments`, as the server sent it. */
  inputSchema: Record<string, unknown>;
};

export type McpServerInfo = {
  /** Pass this as `server` to `call`. */
  id: string;
  /** The name the user gave the server in settings. */
  name: string;
  transport: "stdio" | "http";
  tools: McpTool[];
  /** Set when the server could not be reached; `tools` is then empty. */
  error?: { code: McpClientErrorCode; message: string };
};

/** The server's `tools/call` result as it came back; a tool that failed has `isError: true`. */
export type McpCallResult = {
  content: Array<Record<string, unknown>>;
  structuredContent?: Record<string, unknown>;
  isError?: boolean;
};

/** A `notifications/progress` message for this call. */
export type McpCallProgress = {
  progress: number;
  total?: number;
  message?: string;
};

export type McpClientMethods = {
  /** The servers the user switched on for this plugin, with their tools. Others are never listed. */
  servers(params?: { tools?: boolean }): { servers: McpServerInfo[] };
  /** Calls one tool. Pass `onProgress` from a window to get the server's progress while it runs. */
  call(params: { server: string; tool: string; arguments?: Record<string, unknown> }): McpCallResult;
};

export type McpClientEvents = {
  /** The user changed the servers or what this plugin may use; call `servers()` again. */
  changed: {};
};

export declare const MCP_CLIENT_ERROR_CODES: readonly McpClientErrorCode[];

/**
 * Calls the MCP servers (stdio or Streamable HTTP) the user set up in Settings → AI services. Needs `mcp:client` in
 * `fuyu.permissions`; after install the plugin sees no server until the user switches servers on one by one in the
 * plugin's details. Plugins installed by hand or not trusted never get it. Every call goes into the plugin's access
 * record with the server, the tool and the outcome, never the arguments.
 * @since 0.3.17-beta.6
 */
export const mcpClientV1: ServiceDefinition<McpClientMethods, McpClientEvents, {}>;
