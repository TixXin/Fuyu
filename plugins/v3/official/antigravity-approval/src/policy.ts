export type HookReply = { decision: "allow" } | { decision: "deny"; reason: string } | null;

export interface ToolCall {
  sessionId: string;
  cwd: string | null;
  toolName: string;
  command: string;
  args: Record<string, unknown>;
  transcriptPath: string | null;
}

export interface CliRules {
  alwaysProceed: boolean;
  allow: string[];
  deny: string[];
}

export interface SubmitOutcome {
  decision: "allow" | "deny" | "ask";
  message?: string;
}

export const WATCHED_TOOL = "run_command";
const DENY_REASON = "Denied on the Fuyu island";

const READ_ONLY_COMMANDS = new Set([
  "ls", "dir", "pwd", "cat", "type", "head", "tail", "less", "more", "wc", "echo", "printf", "which", "where", "whoami",
  "rg", "grep", "findstr", "tree", "stat", "file", "du", "df", "date", "env", "printenv", "uname", "hostname",
  "get-childitem", "get-content", "get-location", "get-item", "select-string", "test-path", "resolve-path", "get-command",
]);
const READ_ONLY_SUBCOMMANDS: Record<string, ReadonlySet<string>> = {
  git: new Set(["status", "diff", "log", "show", "blame", "rev-parse", "ls-files", "remote", "describe", "shortlog"]),
  npm: new Set(["ls", "list", "view", "info", "outdated", "why", "explain"]),
  pnpm: new Set(["ls", "list", "why", "outdated"]),
  yarn: new Set(["list", "info", "why", "outdated"]),
  docker: new Set(["ps", "images", "version", "info", "inspect", "logs"]),
  cargo: new Set(["tree", "metadata", "search"]),
  kubectl: new Set(["get", "describe", "logs", "version"]),
};
const READ_ONLY_GH_ACTIONS = new Set(["list", "view", "status", "diff", "checks"]);
const VERSION_FLAGS = new Set(["--version", "-v", "-V", "version"]);
const WRITE_FLAGS = /(^|\s)(-delete|-exec|-execdir|-ok|--output|-o)(\s|=|$)/;

const isObject = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);
const text = (value: unknown): string | null => (typeof value === "string" && value.trim() ? value.trim() : null);

export function parseToolCall(body: unknown): ToolCall | null {
  if (!isObject(body)) return null;
  const sessionId = text(body.conversationId) ?? text(body.session_id);
  const call = isObject(body.toolCall) ? body.toolCall : null;
  const rawName = text(call?.name);
  if (!sessionId || !rawName) return null;
  const toolName = rawName.split("__").pop() ?? rawName;
  const args = isObject(call?.args) ? call.args : {};
  const workspaces = Array.isArray(body.workspacePaths) ? body.workspacePaths : [];
  const cwd = text(body.cwd) ?? text(args.Cwd) ?? workspaces.map(text).find(Boolean) ?? null;
  const command = text(args.CommandLine) ?? text(args.command) ?? "";
  return { sessionId, cwd, toolName, command, args, transcriptPath: text(body.transcriptPath) };
}

export function segments(command: string): string[] {
  return command
    .split(/&&|\|\||;|\||\r?\n/)
    .map((part) => part.trim())
    .filter(Boolean);
}

function words(segment: string): string[] {
  return segment.split(/\s+/).filter(Boolean).map((word) => word.replace(/^["']|["']$/g, ""));
}

function isReadOnlySegment(part: string): boolean {
  const [head = "", sub = "", action = ""] = words(part);
  const name = head.toLowerCase().replace(/\.(exe|cmd)$/, "");
  const verb = sub.toLowerCase();
  if (name === "gh") return verb === "status" || (!verb.startsWith("-") && READ_ONLY_GH_ACTIONS.has(action.toLowerCase()));
  if (name === "find") return !WRITE_FLAGS.test(part);
  if (name === "sed") return !/(^|\s)-i/.test(part);
  if (READ_ONLY_COMMANDS.has(name)) return true;
  const subcommands = READ_ONLY_SUBCOMMANDS[name];
  if (subcommands?.has(verb)) return true;
  return words(part).length === 2 && VERSION_FLAGS.has(sub) && /^[a-z][\w.-]*$/.test(name);
}

const hasRedirect = (command: string) => /[<>`]|\$\(/.test(command);

export function isReadOnly(command: string): boolean {
  if (!command.trim() || hasRedirect(command)) return false;
  const parts = segments(command);
  return parts.length > 0 && parts.every(isReadOnlySegment);
}

export function passesQuietly(command: string, options: { skipReadOnly: boolean; allowPrefixes: readonly string[] }): boolean {
  if (!command.trim() || hasRedirect(command)) return false;
  const parts = segments(command);
  return parts.length > 0 && parts.every((part) => (options.skipReadOnly && isReadOnlySegment(part)) || options.allowPrefixes.some((prefix) => startsWithRule(part, prefix)));
}

export function parseCliRules(raw: unknown): CliRules {
  const rules: CliRules = { alwaysProceed: false, allow: [], deny: [] };
  if (!isObject(raw)) return rules;
  rules.alwaysProceed = raw.toolPermission === "always-proceed";
  const permissions = isObject(raw.permissions) ? raw.permissions : {};
  const prefixes = (list: unknown) =>
    (Array.isArray(list) ? list : [])
      .map((item) => (typeof item === "string" ? /^command\((.+)\)$/.exec(item.trim())?.[1]?.trim() : undefined))
      .filter((item): item is string => Boolean(item));
  rules.allow = prefixes(permissions.allow);
  rules.deny = prefixes(permissions.deny);
  return rules;
}

function startsWithRule(segment: string, prefix: string): boolean {
  return segment === prefix || segment.startsWith(`${prefix} `);
}

export function cliDecidesAlone(command: string, rules: CliRules): boolean {
  if (rules.alwaysProceed) return true;
  const parts = segments(command);
  if (parts.length === 0) return false;
  if (parts.some((part) => rules.deny.some((prefix) => startsWithRule(part, prefix)))) return true;
  return parts.every((part) => rules.allow.some((prefix) => startsWithRule(part, prefix)));
}

export function isCliSession(transcriptPath: string | null): boolean {
  return Boolean(transcriptPath && /[\\/]\.gemini[\\/]antigravity-cli[\\/]/.test(transcriptPath));
}

export function toolInputFor(call: ToolCall): { command: string; cwd?: string } {
  const input: { command: string; cwd?: string } = { command: call.command };
  if (call.cwd) input.cwd = call.cwd;
  return input;
}

export function replyFor(outcome: SubmitOutcome): HookReply {
  if (outcome.decision === "allow") return { decision: "allow" };
  if (outcome.decision === "deny") return { decision: "deny", reason: outcome.message?.trim() || DENY_REASON };
  return null;
}
