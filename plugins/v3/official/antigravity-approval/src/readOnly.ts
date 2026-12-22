import { onlyReads, READS_BY_ARGUMENT } from "./readOnlyArgs.ts";
import { isHarmlessAssignment, isPlainVersionQuery } from "./readOnlyEnv.ts";
import { subcommandOnlyReads } from "./readOnlySubcommands.ts";
import { readings, scanCommand, type CommandPart, type Words } from "./shell.ts";
import { isHighRisk } from "./triage.ts";

const POSIX_READ_ONLY = new Set([
  "ls", "pwd", "cat", "head", "tail", "less", "more", "wc", "echo", "printf", "which", "whoami",
  "rg", "grep", "tree", "stat", "file", "du", "df", "date", "env", "printenv", "uname", "hostname",
  "find", "sed", "basename", "dirname", "realpath", "readlink", "cut", "tr", "sort", "uniq", "diff", "cmp", "id", "uptime", "ps",
]);

const POWERSHELL_READ_ONLY = new Set([
  "dir", "type", "findstr",
  "get-childitem", "get-content", "get-location", "get-item", "get-itemproperty", "select-string", "test-path", "resolve-path",
  "split-path", "join-path", "get-command", "get-date", "get-host", "get-process", "get-service", "get-variable", "get-alias",
  "get-help", "get-filehash",
  "select-object", "where-object", "measure-object", "format-table", "format-list", "format-wide", "sort-object", "group-object",
  "out-string", "convertto-json", "convertfrom-json", "get-unique", "compare-object",
]);

const POWERSHELL_ALIASES = new Set([
  "gci", "gc", "gl", "gi", "gp", "sls", "gcm", "gps", "gsv", "gv", "gal",
  "select", "where", "measure", "ft", "fl", "fw", "group", "gu", "compare",
]);

const SCRIPT_LAUNCHED = /^(npm|pnpm|yarn)\.cmd$/;
const NETWORK_SHARE = /^[\\/]{2}[^\\/\s]+[\\/]+[^\\/\s]/;
const HIDDEN_HOME_PATTERN = /^(?:~|\$HOME|\$\{HOME\}|\$env:USERPROFILE)[\\/]\.[^\\/]*[*?[]/i;

function wordsOnlyRead({ tokens: all, odd }: Words, piped: boolean, platform: string): boolean {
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
  if (isPlainVersionQuery(name, args)) return !piped;
  const unsettled = rest.some((token) => token.open);
  const viaSubcommand = subcommandOnlyReads(name, args);
  if (viaSubcommand !== null) return viaSubcommand && (name === "gh" || !unsettled);
  if (READS_BY_ARGUMENT.has(name) && unsettled) return false;
  if (name === "sed" && rest.some((token) => token.expands)) return false;
  if (POSIX_READ_ONLY.has(name)) return onlyReads(name, args);
  return POWERSHELL_READ_ONLY.has(name) || (platform === "win32" && POWERSHELL_ALIASES.has(name));
}

export function partOnlyReads(part: CommandPart, platform: string): boolean {
  if (/^#(?:\s|$)/.test(part.text)) return true;
  return readings(part.text).every((words) => wordsOnlyRead(words, part.piped, platform));
}

export function partIsSensitive(part: CommandPart): boolean {
  if (isHighRisk(part.text)) return true;
  return readings(part.text).some(({ tokens }) => isHighRisk(tokens.map((token) => token.text).join(" ")) || tokens.some((token) => HIDDEN_HOME_PATTERN.test(token.text)));
}

export function isReadOnly(command: string, platform: string = process.platform): boolean {
  const { parts, unsafe } = scanCommand(command, platform);
  return !unsafe && parts.length > 0 && parts.every((part) => partOnlyReads(part, platform));
}
