import type { Issue } from "../index.mjs";
import type { DiagnosisProblem } from "@fuyu/plugin-base/diagnosis";

export type DevLogKind = "log" | "error" | "status" | "diagnosis" | "reload" | "perf" | "call";
export declare const LOG_KINDS: readonly DevLogKind[];

export interface McpTool {
  name: string;
  description: string;
  inputSchema: Record<string, unknown>;
  annotations?: { readOnlyHint?: boolean; destructiveHint?: boolean; idempotentHint?: boolean; openWorldHint?: boolean };
}
/** The tools `fuyu-plugin dev-mcp` serves: reload, logs, diag, shots, call, emit, trigger, data and reset_data. */
export declare const DEV_TOOLS: readonly McpTool[];

export interface DevMcpTarget {
  /** The plugin folder, holding its package.json. */
  dir: string;
  /** The plugin host data directory holding plugins.yml and dev-logs/. */
  dataDir: string;
  alive?: (pid: number) => boolean;
  fetchImpl?: (input: any, init?: any) => Promise<any>;
  env?: Record<string, string | undefined>;
}
export type McpMessage = { jsonrpc?: "2.0"; id?: string | number | null; method: string; params?: any };
export type McpAnswer = { jsonrpc: "2.0"; id: string | number | null; result?: any; error?: { code: number; message: string } } | null;
/** Runs one dev tool by name and returns its answer; throws for unknown tools, bad arguments and when Fuyu is not running. */
export declare function callDevTool(name: string, args: Record<string, unknown> | undefined, target: DevMcpTarget): Promise<unknown> | unknown;
/** Answers one MCP JSON-RPC message (initialize, ping, tools/list, tools/call) for the dev tools; null for notifications. A tool result has `isError: true` whenever the matching command would exit 1: a failed call, an event nobody listened to, a reload that did not end running, a diagnosis with an error. */
export declare function devMcpServer(target: DevMcpTarget): (message: McpMessage) => Promise<McpAnswer>;
/** Serves the dev tools over stdio, one JSON-RPC message per line, until the input ends. */
export declare function runDevMcp(options: DevMcpTarget & { input?: AsyncIterable<string | Uint8Array>; output?: { write(text: string): unknown } }): Promise<0>;

export declare const RELOAD_WAIT_MS: number;
export declare class FuyuNotRunning extends Error {}
/** Whether the plugin host that last wrote dev-logs/host.json in `dataDir` still runs. */
export declare function hostAlive(dataDir: string, alive?: (pid: number) => boolean): boolean;
export interface ReloadOptions {
  dataDir: string;
  /** Build from source first (default true). */
  build?: boolean;
  /** Build output folder, `build/package/` by default. */
  outDir?: string;
  /** How long to wait for the plugin to run or fail. */
  waitMs?: number;
  pollMs?: number;
  alive?: (pid: number) => boolean;
  onBuilt?: (built: { outDir: string; manifest: Record<string, any>; warnings: Issue[] }) => void;
}
export interface ReloadResult {
  id: string;
  built: boolean;
  outDir: string;
  /** The plugin was not registered as an enabled development plugin with this build, so reload registered it. */
  registered: boolean;
  /** When the reload started, in milliseconds since 1970. */
  since: number;
  warnings: Issue[];
  /** running, failed, waiting, disabled, or another state when it did not settle in time; null when Fuyu said nothing. */
  state: string | null;
  settled: boolean;
  reloaded?: boolean;
}
/** Builds the plugin, registers it in plugins.yml as source: dev if needed (else touches the build so Fuyu reloads it) and waits until it runs or fails. Throws FuyuNotRunning when no Fuyu takes it up, BuildError when the build fails. */
export declare function reloadPlugin(dir: string, options: ReloadOptions): Promise<ReloadResult>;

export declare const DIAGNOSIS_DOCS: string;
export interface ReloadReport {
  plugin: string;
  state: string;
  settled: boolean;
  note?: string;
  built: boolean;
  registered: boolean;
  outDir: string;
  ms: number;
  problems: (DiagnosisProblem & { message: string; fix: string; docs: string })[];
  /** The plugin's development log since the reload began, as text lines. */
  lines: string[];
  earlierLines?: number;
  warnings: Issue[];
}
/** What reload answers: the state, the problems from Fuyu's live diagnosis with a fix and docs link, and the log since the reload began. */
export declare function reloadReport(result: ReloadResult, options: { dataDir: string; alive?: (pid: number) => boolean; locale?: "en" | "zh-CN" }): ReloadReport;
