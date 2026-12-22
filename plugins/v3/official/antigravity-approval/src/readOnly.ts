import { FIND_WRITERS, onlyReads, READS_BY_ARGUMENT } from "./readOnlyArgs.ts";
import { isHarmlessAssignment, isPlainVersionQuery } from "./readOnlyEnv.ts";
import { subcommandOnlyReads } from "./readOnlySubcommands.ts";
import { CMD, readings, readWords, scanCommand, type CommandPart, type Words } from "./shell.ts";
import { isHighRisk } from "./triage.ts";

const POSIX_READ_ONLY = new Set([
  "ls", "pwd", "cat", "head", "tail", "less", "more", "wc", "echo", "printf", "which", "whoami",
  "rg", "grep", "tree", "stat", "file", "du", "df", "date", "uname", "hostname", "nl", "shasum", "jq", "test", "[", "command", "true", "cd",
  "find", "sed", "basename", "dirname", "realpath", "readlink", "cut", "tr", "sort", "uniq", "diff", "cmp", "id", "uptime", "ps",
]);

const POWERSHELL_READ_ONLY = new Set([
  "dir", "type", "findstr",
  "get-childitem", "get-content", "get-location", "get-item", "get-itemproperty", "select-string", "test-path", "resolve-path",
  "split-path", "join-path", "get-command", "get-date", "get-host", "get-process", "get-service", "get-variable", "get-alias",
  "get-help", "get-filehash", "set-location",
  "select-object", "where-object", "measure-object", "format-table", "format-list", "format-wide", "sort-object", "group-object",
  "out-string", "convertto-json", "convertfrom-json", "get-unique", "compare-object",
]);

const POWERSHELL_ALIASES = new Set([
  "gci", "gc", "gl", "gi", "gp", "sls", "gcm", "gps", "gsv", "gv", "gal",
  "select", "where", "measure", "ft", "fl", "fw", "group", "gu", "compare",
]);

const CHANGES_FOLDER = new Set(["cd", "set-location"]);
const COUNTS_ARGUMENTS = new Set(["uniq", "sed", "date", "hostname", "printf", "test", "[", "jq", "command", "cd", "set-location"]);
const FILE_ENDING = /^\*\.\w+$/;
const LONE_VARIABLE = /^\$(?:\w+|\{\w+\})$/;
const FILLS_PATTERNS = new Set(["find", "sort", "uniq", "sed", "tree", "less", "file"]);
const PLAIN_PATTERN = /^[\w./*?-]+$/;
const SCRIPT_LAUNCHED = /^(npm|pnpm|yarn)\.cmd$/;
const NETWORK_SHARE = /^[\\/]{2}[^\\/\s]+[\\/]+[^\\/\s]/;
const HIDDEN_PATTERN = /(?:^|[\\/:=])\.[^\\/]*[*?[]/;
const SECRET_VARIABLE = /\$\{?(?:env:)?\w*(?:TOKEN|SECRET|PASSW|API_?KEY|CREDENTIAL)/i;
const ENVIRONMENT_DRIVE = /^env:/i;

function fillsIntoOption(name: string, arg: string): boolean {
  if (!/[*?[]/.test(arg)) return false;
  if (name === "uniq") return true;
  if (!/^[-*?[]/.test(arg)) return false;
  if (name !== "find" || !PLAIN_PATTERN.test(arg)) return true;
  const pattern = new RegExp(`^${arg.replace(/\./g, "\\.").replace(/\*+/g, ".*").replace(/\?/g, ".")}$`);
  return [...FIND_WRITERS].some((writer) => pattern.test(writer));
}

function wordsOnlyRead(words: Words, piped: boolean, platform: string, runsOn = false): boolean {
  const note = words.tokens.findIndex((token) => token.notes);
  return callOnlyReads(words, piped, platform, runsOn) && (note < 1 || callOnlyReads({ ...words, tokens: words.tokens.slice(0, note) }, piped, platform, runsOn));
}

function callOnlyReads({ tokens: all, odd }: Words, piped: boolean, platform: string, runsOn: boolean): boolean {
  if (odd || all.length === 0) return false;
  let start = 0;
  while (start < all.length && /^[A-Za-z_]\w*=/.test(all[start].text)) {
    if (!isHarmlessAssignment(all[start].text)) return false;
    start += 1;
  }
  const [head, ...rest] = all.slice(start);
  if (!head || head.open || head.expands) return false;
  const lower = head.text.toLowerCase();
  const name = SCRIPT_LAUNCHED.exec(lower)?.[1] ?? lower.replace(/\.exe$/, "");
  const args = rest.map((token) => token.text);
  if (args.some((arg) => NETWORK_SHARE.test(arg))) return false;
  if (platform === "win32" && name === "sort" && args.some((arg) => /^\/o/i.test(arg))) return false;
  if (platform === "win32" && FILLS_PATTERNS.has(name) && args.some((arg) => fillsIntoOption(name, arg))) return false;
  if (isPlainVersionQuery(name, runsOn ? args.slice(0, 1) : args)) return !piped;
  if (runsOn && CHANGES_FOLDER.has(name)) return true;
  const unsettled = rest.some((token) => token.splits || (token.open && !(name === "find" && FILE_ENDING.test(token.text))));
  const viaSubcommand = subcommandOnlyReads(name, args);
  if (viaSubcommand !== null) return viaSubcommand && (name === "gh" ? rest.every((token) => !token.globs && (!token.splits || LONE_VARIABLE.test(token.text))) : !unsettled);
  if (READS_BY_ARGUMENT.has(name) && unsettled) return false;
  if (name === "sed" && rest.some((token) => token.expands)) return false;
  if (COUNTS_ARGUMENTS.has(name) && rest.some((token) => token.globs)) return false;
  if (CHANGES_FOLDER.has(name)) return rest.every((token) => !token.expands) && onlyReads("cd", args);
  if (POSIX_READ_ONLY.has(name)) return onlyReads(name, args);
  return POWERSHELL_READ_ONLY.has(name) || (platform === "win32" && POWERSHELL_ALIASES.has(name));
}

export function partOnlyReads(part: CommandPart, platform: string): boolean {
  if (/^#(?:\s|$)/.test(part.text)) return true;
  return readings(part.text, platform).every((words) => wordsOnlyRead(words, part.piped, platform));
}

export function joinedOnlyReads(part: CommandPart, platform: string): boolean {
  return wordsOnlyRead(readWords(part.text, CMD), part.piped, platform, true);
}

export function partIsSensitive(part: CommandPart, platform: string): boolean {
  if (isHighRisk(part.text)) return true;
  return readings(part.text, platform).some(
    ({ tokens }) =>
      isHighRisk(tokens.map((token) => token.text).join(" ")) ||
      tokens.some((token) => (token.globs && HIDDEN_PATTERN.test(token.text)) || (token.expands && SECRET_VARIABLE.test(token.text)) || ENVIRONMENT_DRIVE.test(token.text)),
  );
}

export function isReadOnly(command: string, platform: string = process.platform): boolean {
  const { parts, joined, unsafe } = scanCommand(command, platform);
  return !unsafe && parts.length > 0 && parts.every((part) => partOnlyReads(part, platform)) && joined.every((part) => joinedOnlyReads(part, platform));
}
