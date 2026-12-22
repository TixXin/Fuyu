import { gitOnlyReads, onlyReads, steersProgram } from "./readOnlyArgs.ts";
import { isHighRisk } from "./triage.ts";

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

interface GlobalFlagSpec {
  valueFlags: ReadonlySet<string>;
  boolFlags: ReadonlySet<string>;
}

interface CommandScan {
  segments: string[];
  unsafe: boolean;
}

export const WATCHED_TOOL = "run_command";
const DENY_REASON = "Denied on the Fuyu island";

const POSIX_READ_ONLY = new Set([
  "ls", "pwd", "cat", "head", "tail", "less", "more", "wc", "echo", "printf", "which", "whoami",
  "rg", "grep", "tree", "stat", "file", "du", "df", "date", "env", "printenv", "uname", "hostname",
  "find", "sed", "basename", "dirname", "realpath", "readlink", "cut", "tr", "uniq", "diff", "cmp", "id", "uptime", "ps",
]);

const POWERSHELL_READ_ONLY = new Set([
  "dir", "type", "findstr",
  "get-childitem", "gci", "get-content", "gc", "get-location", "gl", "get-item", "gi",
  "get-itemproperty", "gp", "select-string", "sls", "test-path", "resolve-path", "split-path", "join-path",
  "get-command", "gcm", "get-date", "get-host", "get-process", "gps", "get-service", "gsv",
  "get-variable", "gv", "get-alias", "gal", "get-help", "get-filehash", "get-clipboard",
]);

const POWERSHELL_PIPELINE_READ_ONLY = new Set([
  "select-object", "select", "where-object", "where", "?", "measure-object", "measure",
  "format-table", "ft", "format-list", "fl", "format-wide", "fw",
  "sort-object", "group-object", "group", "out-string",
  "convertto-json", "convertfrom-json", "get-unique", "gu", "compare-object", "compare",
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

const GLOBAL_FLAGS: Record<string, GlobalFlagSpec> = {
  git: {
    valueFlags: new Set(["-C", "--git-dir", "--work-tree", "--namespace"]),
    boolFlags: new Set([
      "--no-pager", "-P", "--paginate", "-p", "--bare", "--no-replace-objects",
      "--literal-pathspecs", "--glob-pathspecs", "--noglob-pathspecs", "--icase-pathspecs", "--no-optional-locks",
    ]),
  },
  gh: {
    valueFlags: new Set(["-R", "--repo", "--hostname"]),
    boolFlags: new Set(),
  },
  pnpm: {
    valueFlags: new Set(["-C", "--dir", "-F", "--filter"]),
    boolFlags: new Set(["--silent", "-s", "--offline"]),
  },
  npm: {
    valueFlags: new Set(["--prefix", "-w", "--workspace", "--loglevel"]),
    boolFlags: new Set(["--silent", "-s", "--workspaces", "--ws", "--json"]),
  },
  yarn: {
    valueFlags: new Set(["--cwd"]),
    boolFlags: new Set(["--silent", "-s", "--json"]),
  },
  cargo: {
    valueFlags: new Set(["--manifest-path", "--color"]),
    boolFlags: new Set(["--quiet", "-q", "--verbose", "-v", "--offline", "--frozen", "--locked"]),
  },
  docker: {
    valueFlags: new Set(["-H", "--host", "-c", "--context", "-l", "--log-level"]),
    boolFlags: new Set(["-D", "--debug", "--tls", "--tlsverify"]),
  },
  kubectl: {
    valueFlags: new Set(["-n", "--namespace", "--context", "--cluster", "--user", "--kubeconfig", "--request-timeout", "-s", "--server"]),
    boolFlags: new Set(["--insecure-skip-tls-verify"]),
  },
};

const READ_ONLY_GH_ACTIONS = new Set(["list", "view", "status", "diff", "checks"]);
const VERSION_FLAGS = new Set(["--version", "-v", "-V", "version"]);
const ENV_ASSIGN = /^[A-Za-z_][A-Za-z0-9_]*=/;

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

function scanCommand(command: string): CommandScan {
  const result: string[] = [];
  let current = "";
  let quote: "'" | '"' | null = null;
  let unsafe = false;
  const flush = () => {
    const trimmed = current.trim();
    if (trimmed) result.push(trimmed);
    current = "";
  };
  for (let i = 0; i < command.length; i += 1) {
    const ch = command[i];
    const next = command[i + 1] ?? "";
    if (quote === "'") {
      if (ch === "'") quote = null;
      current += ch;
      continue;
    }
    if (quote === '"') {
      if (ch === "\\" && (next === '"' || next === "\\" || next === "$" || next === "`")) {
        if (next === '"') unsafe = true;
        current += ch + next;
        i += 1;
        continue;
      }
      if (ch === "`" || (ch === "$" && next === "(")) unsafe = true;
      if (ch === '"') quote = null;
      current += ch;
      continue;
    }
    if (ch === "'" || ch === '"') {
      if (command[i - 1] === "\\") unsafe = true;
      quote = ch;
      current += ch;
      continue;
    }
    if (ch === "(" && command[i - 1] !== "\\") unsafe = true;
    if (ch === "<" || ch === ">" || ch === "`" || (ch === "$" && next === "(")) {
      unsafe = true;
      current += ch;
      continue;
    }
    if (ch === "\r" || ch === "\n" || ch === ";") {
      flush();
      continue;
    }
    if ((ch === "&" && next === "&") || (ch === "|" && next === "|")) {
      flush();
      i += 1;
      continue;
    }
    if (ch === "|") {
      flush();
      continue;
    }
    if (ch === "&") {
      unsafe = true;
      current += ch;
      continue;
    }
    current += ch;
  }
  flush();
  if (quote !== null) unsafe = true;
  return { segments: result, unsafe };
}

export function segments(command: string): string[] {
  return scanCommand(command).segments;
}

function tokenize(segment: string): string[] {
  const tokens: string[] = [];
  let current = "";
  let quote: "'" | '"' | null = null;
  let hasToken = false;
  for (let i = 0; i < segment.length; i += 1) {
    const ch = segment[i];
    const next = segment[i + 1] ?? "";
    if (quote === "'") {
      if (ch === "'") quote = null;
      else current += ch;
      continue;
    }
    if (quote === '"') {
      if (ch === "\\" && (next === '"' || next === "\\")) {
        current += next;
        i += 1;
      } else if (ch === '"') {
        quote = null;
      } else {
        current += ch;
      }
      continue;
    }
    if (/\s/.test(ch)) {
      if (hasToken) {
        tokens.push(current);
        current = "";
        hasToken = false;
      }
      continue;
    }
    hasToken = true;
    if (ch === "'" || ch === '"') quote = ch;
    else current += ch;
  }
  if (hasToken) tokens.push(current);
  return tokens;
}

function hasUnquotedBraces(segment: string): boolean {
  let quote: "'" | '"' | null = null;
  for (let i = 0; i < segment.length; i += 1) {
    const ch = segment[i];
    const next = segment[i + 1] ?? "";
    if (quote === "'") {
      if (ch === "'") quote = null;
      continue;
    }
    if (quote === '"') {
      if (ch === "\\" && (next === '"' || next === "\\")) i += 1;
      else if (ch === '"') quote = null;
      continue;
    }
    if (ch === "'" || ch === '"') quote = ch;
    else if (ch === "{" || ch === "}") return true;
  }
  return false;
}

function positionalArgs(tokens: readonly string[], spec?: GlobalFlagSpec): string[] {
  let index = 1;
  while (index < tokens.length) {
    const token = tokens[index];
    if (!token.startsWith("-") || token === "-") break;
    if (token === "--") return [];
    const eq = token.indexOf("=");
    if (eq > 0) {
      const flag = token.slice(0, eq);
      if (spec?.valueFlags.has(flag)) {
        index += 1;
        continue;
      }
      break;
    }
    if (spec?.valueFlags.has(token)) {
      if (index + 1 >= tokens.length) return [];
      index += 2;
      continue;
    }
    if (spec?.boolFlags.has(token)) {
      index += 1;
      continue;
    }
    break;
  }
  return tokens.slice(index);
}

function isReadOnlySegment(part: string): boolean {
  const rawTokens = tokenize(part);
  let start = 0;
  while (start < rawTokens.length && ENV_ASSIGN.test(rawTokens[start])) {
    if (steersProgram(rawTokens[start])) return false;
    start += 1;
  }
  const tokens = rawTokens.slice(start);
  const head = tokens[0] ?? "";
  if (!head) return false;
  const name = head.toLowerCase().replace(/\.(exe|cmd)$/, "");
  if (name === "gh") {
    const args = positionalArgs(tokens, GLOBAL_FLAGS.gh);
    const sub = (args[0] ?? "").toLowerCase();
    const action = (args[1] ?? "").toLowerCase();
    return sub === "status" || (Boolean(sub) && !sub.startsWith("-") && READ_ONLY_GH_ACTIONS.has(action));
  }
  if (!onlyReads(name, tokens.slice(1))) return false;
  if (name === "sort") return !hasUnquotedBraces(part);
  if (POSIX_READ_ONLY.has(name) || POWERSHELL_READ_ONLY.has(name)) return true;
  if (POWERSHELL_PIPELINE_READ_ONLY.has(name)) return !hasUnquotedBraces(part);
  const subcommands = READ_ONLY_SUBCOMMANDS[name];
  if (subcommands) {
    const args = positionalArgs(tokens, GLOBAL_FLAGS[name]);
    const verb = (args[0] ?? "").toLowerCase();
    if (subcommands.has(verb)) return name !== "git" || gitOnlyReads(verb, args.slice(1));
  }
  return tokens.length === 2 && VERSION_FLAGS.has(tokens[1]) && /^[a-z][\w.-]*$/.test(name);
}

export function isReadOnly(command: string): boolean {
  if (!command.trim()) return false;
  const { segments: parts, unsafe } = scanCommand(command);
  return !unsafe && parts.length > 0 && parts.every(isReadOnlySegment);
}

export function passesQuietly(command: string, options: { skipReadOnly: boolean; allowPrefixes: readonly string[] }): boolean {
  if (!command.trim()) return false;
  const { segments: parts, unsafe } = scanCommand(command);
  if (unsafe || parts.length === 0) return false;
  return parts.every((part) => (options.skipReadOnly && isReadOnlySegment(part) && !isHighRisk(part)) || options.allowPrefixes.some((prefix) => startsWithRule(part, prefix)));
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
