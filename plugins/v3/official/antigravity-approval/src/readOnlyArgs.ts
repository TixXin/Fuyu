import { sedOnlyPrints } from "./sedScript.ts";

const FIND_WRITERS = new Set(["-delete", "-exec", "-execdir", "-ok", "-okdir", "-fprint", "-fprint0", "-fprintf", "-fls"]);
const HOSTNAME_QUERIES = new Set(["-f", "-s", "-i", "-I", "-d", "-a", "-A", "--fqdn", "--short"]);
const DATE_VALUE_FLAGS = new Set(["-d", "-r", "--date", "--reference"]);
const DATE_ISO = /^-I(?:date|hours|minutes|seconds|ns)?$/;
const UNIQ_VALUE_FLAGS = new Set(["-f", "-s", "-w"]);
const SORT_OBJECT_FLAGS = new Set(["-property", "-descending"]);
const SORT_EXE_OUTPUT = /^\/o(?:u(?:t(?:p(?:ut?)?)?)?)?$/i;
const PAGER_LONG_FLAGS = new Set(["--no-init", "--quit-if-one-screen", "--RAW-CONTROL-CHARS", "--chop-long-lines", "--LINE-NUMBERS", "--line-numbers", "--ignore-case"]);
const PRINTF_STORES = /%[-+ #0-9.*]*[hlLqjzt]*n/;

export const READS_BY_ARGUMENT: ReadonlySet<string> = new Set(["find", "sed", "sort", "uniq", "tree", "less", "more", "rg", "file", "date", "hostname", "printf"]);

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
      return positionals(args, UNIQ_VALUE_FLAGS).length < 2;
    default:
      return true;
  }
}
