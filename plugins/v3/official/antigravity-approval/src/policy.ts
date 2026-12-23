import type { ApprovalMode } from "./model.ts";
import { joinedOnlyReads, partIsSensitive, partOnlyReads } from "./readOnly.ts";
import { scanCommand, type CommandPart } from "./shell.ts";

export { isReadOnly } from "./readOnly.ts";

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
  reason?: string;
  message?: string;
}

export const WATCHED_TOOL = "run_command";
export const MAX_READ_CHARS = 16 * 1024;
const DENY_REASON = "Denied on the Fuyu island";

export type NoAnswer = "unasked" | "late" | "expired" | "failed" | "stopped";
const NO_ANSWER_REASONS: Record<NoAnswer, string> = {
  unasked: "Not run: too many commands were waiting for approval on the Fuyu island, so nobody could be asked about this one in time. Wait until the earlier ones are answered, then try again.",
  late: "Not run: nobody answered on the Fuyu island in time. Tell the user it is waiting for their approval before trying again.",
  expired: "Not run: the time to answer on the Fuyu island ran out. Tell the user it is waiting for their approval before trying again.",
  stopped: "Not run: approval on the Fuyu island stopped or restarted before anyone answered. Try again, and tell the user if it happens again.",
  failed: "Not run: Fuyu could not show this command for approval. Tell the user before trying again.",
};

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
  return scanCommand(command).parts.map((part) => part.text);
}

export function passesQuietly(command: string, options: { skipReadOnly: boolean; allowPrefixes: readonly string[] }, platform: string = process.platform): boolean {
  if (command.length > MAX_READ_CHARS) return false;
  const { parts, joined, unsafe } = scanCommand(command, platform);
  if (unsafe || parts.length === 0) return false;
  const passes = (onlyReads: (part: CommandPart, platform: string) => boolean) => (part: CommandPart) =>
    (options.skipReadOnly && onlyReads(part, platform) && !partIsSensitive(part, platform)) || options.allowPrefixes.some((prefix) => startsWithRule(part.text, prefix));
  return parts.every(passes(partOnlyReads)) && joined.every(passes(joinedOnlyReads));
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
  if (command.length > MAX_READ_CHARS) return false;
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

export function replyWithoutAnswer(why: NoAnswer, mode: ApprovalMode): HookReply {
  if (mode === "turbo" || (mode === "triage" && why === "late")) return null;
  return { decision: "deny", reason: NO_ANSWER_REASONS[why] };
}

export function replyFor(outcome: SubmitOutcome): HookReply {
  if (outcome.decision === "allow") return { decision: "allow" };
  if (outcome.decision === "deny") return { decision: "deny", reason: outcome.message?.trim() || DENY_REASON };
  return null;
}
