import { sedOnlyPrints } from "./sedScript.ts";

export const FIND_WRITERS = new Set(["-delete", "-exec", "-execdir", "-ok", "-okdir", "-fprint", "-fprint0", "-fprintf", "-fls"]);
const HOSTNAME_QUERIES = new Set(["-f", "-s", "-i", "-I", "-d", "-a", "-A", "--fqdn", "--short"]);
const DATE_VALUE_FLAGS = new Set(["-d", "-r", "--date", "--reference"]);
const DATE_ISO = /^-I(?:date|hours|minutes|seconds|ns)?$/;
const UNIQ_VALUE_FLAGS = new Set(["-f", "-s", "-w"]);
const SORT_OBJECT_FLAGS = new Set(["-property", "-descending"]);
const SORT_EXE_OUTPUT = /^\/o[^/]*$/i;
const PAGER_LONG_FLAGS = new Set(["--no-init", "--quit-if-one-screen", "--RAW-CONTROL-CHARS", "--chop-long-lines", "--LINE-NUMBERS", "--line-numbers", "--ignore-case"]);
const UNIQ_FLAGS = /^-(?:[cdDuiz]+|[fsw]\d*)$|^--(?:count|repeated|unique|ignore-case|zero-terminated|(?:skip-fields|skip-chars|check-chars)=\d+)$/;
const JQ_FLAGS = new Set([
  "--null-input", "--raw-input", "--slurp", "--compact-output", "--raw-output", "--raw-output0", "--join-output", "--ascii-output", "--sort-keys", "--color-output",
  "--monochrome-output", "--tab", "--indent", "--unbuffered", "--stream", "--stream-errors", "--seq", "--arg", "--argjson", "--slurpfile", "--rawfile", "--args", "--jsonargs", "--exit-status",
]);
const TEST_WORDS = new Set(["-f", "-d", "-e", "-r", "-w", "-x", "-s", "-L", "-h", "-z", "-n", "-a", "-o", "-nt", "-ot", "-ef"]);
const PLAIN_FOLDER = /^(?:~|[A-Za-z]:)?[\p{L}\p{N}_ .@\\/+-]*$/u;
const PRINTF_STORES = /%[-+ #0-9.*]*[hlLqjzt]*n/;

export const READS_BY_ARGUMENT: ReadonlySet<string> = new Set(["find", "sed", "sort", "uniq", "tree", "less", "more", "rg", "file", "date", "hostname", "printf", "jq", "test", "[", "command", "cd", "set-location", "ps"]);

const shortFlag = (args: readonly string[], letters: RegExp) => args.some((arg) => /^-[a-z]/i.test(arg) && letters.test(arg.slice(1)));

export function longFlag(args: readonly string[], ...names: string[]): boolean {
  return args.some((arg) => {
    const given = arg.split("=", 1)[0];
    return given.length > 2 && given.startsWith("--") && names.some((name) => name.startsWith(given));
  });
}

function positionals(args: readonly string[], valueFlags: ReadonlySet<string>): string[] {
  const out: string[] = [];
  for (let i = 0; i < args.length; i += 1) {
    if (args[i] === "--") return [...out, ...args.slice(i + 1)];
    if (valueFlags.has(args[i])) i += 1;
    else if (!args[i].startsWith("-") || args[i] === "-") out.push(args[i]);
  }
  return out;
}

function pagerOnlyShows(arg: string): boolean {
  if (arg.startsWith("+")) return /^\+\d*[GF]?$/.test(arg);
  if (arg.startsWith("--")) return PAGER_LONG_FLAGS.has(arg);
  return !arg.startsWith("-") || /^-(?:\d+|[NRSFXiIeEgGmMnqQsuUwW]+)?$/.test(arg);
}

export const readsEnvironment = (filter: string) => /(?:^|[^.\w"])env\b|\$(?:ENV|__prog)/.test(filter);

function testOnlyCompares(args: readonly string[]): boolean {
  return args.every((arg) => (!arg.startsWith("-") || TEST_WORDS.has(arg)) && !/[[`]|\$\(/.test(arg));
}

export function onlyReads(name: string, args: readonly string[]): boolean {
  switch (name) {
    case "find":
      return !args.some((arg) => FIND_WRITERS.has(arg));
    case "sed":
      return sedOnlyPrints(args);
    case "sort":
      return (
        !longFlag(args, "--output", "--compress-program") &&
        !args.some((arg) => SORT_EXE_OUTPUT.test(arg)) &&
        !shortFlag(args.filter((arg) => !SORT_OBJECT_FLAGS.has(arg.toLowerCase())), /o/i)
      );
    case "tree":
      return !shortFlag(args, /[oOR]/);
    case "less":
    case "more":
      return args.every(pagerOnlyShows);
    case "rg":
      return !longFlag(args, "--pre", "--hostname-bin");
    case "file":
      return !shortFlag(args, /C/) && !longFlag(args, "--compile");
    case "env":
      return args.length === 0;
    case "printf":
      return !args[0]?.startsWith("-") && !PRINTF_STORES.test(args[0] ?? "");
    case "date":
      return (
        !longFlag(args, "--set") &&
        !shortFlag(args.filter((arg) => !DATE_ISO.test(arg)), /s/) &&
        positionals(args, DATE_VALUE_FLAGS).every((arg) => arg.startsWith("+") || arg.toLowerCase() === "/t")
      );
    case "hostname":
      return args.every((arg) => HOSTNAME_QUERIES.has(arg));
    case "uniq":
      return args.every((arg) => arg === "-" || arg === "--" || !arg.startsWith("-") || UNIQ_FLAGS.test(arg)) && positionals(args, UNIQ_VALUE_FLAGS).length < 2;
    case "jq":
      return args.every((arg) => (/^-[nRscrjaSCMe]+$/.test(arg) || !arg.startsWith("-") || JQ_FLAGS.has(arg)) && !readsEnvironment(arg));
    case "test":
      return testOnlyCompares(args);
    case "[":
      return args.at(-1) === "]" && testOnlyCompares(args.slice(0, -1));
    case "command":
      return args.length > 1 && /^-[vV]$/.test(args[0]) && args.slice(1).every((arg) => !arg.startsWith("-"));
    case "ps":
      return !args.some((arg, at) => (arg.startsWith("-") ? /^-[A-Za-z]*E/.test(arg) : !args[at - 1]?.startsWith("-") && /^[a-z]*e[a-z]*$/i.test(arg)));
    case "cd":
      return args.length === 0 || (args.length === 1 && /^[^-+]/.test(args[0]) && PLAIN_FOLDER.test(args[0]));
    default:
      return true;
  }
}
