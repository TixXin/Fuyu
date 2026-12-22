const FIND_WRITERS = new Set(["-delete", "-exec", "-execdir", "-ok", "-okdir", "-fprint", "-fprint0", "-fprintf", "-fls"]);
const HOSTNAME_QUERIES = new Set(["-f", "-s", "-i", "-I", "-d", "-a", "-A", "--fqdn", "--short"]);
const DATE_VALUE_FLAGS = new Set(["-d", "-r", "--date", "--reference"]);
const UNIQ_VALUE_FLAGS = new Set(["-f", "-s", "-w"]);
const GIT_REMOTE_QUERIES = new Set(["-v", "--verbose", "show", "get-url"]);
const SORT_OBJECT_FLAGS = new Set(["-property", "-descending"]);
const STEERING_ENV = /^(?:GIT_\w+|\w*PAGER|LD_\w+|DYLD_\w+|LESS\w*|\w*PATH|\w*OPTIONS|\w*EDITOR|BASH_ENV|ENV)$/i;
const HARMLESS_ENV_VALUES = new Set(["", "0", "1", "cat"]);

const shortFlag = (args: readonly string[], letters: RegExp) => args.some((arg) => /^-[a-z]/i.test(arg) && letters.test(arg.slice(1)));
const longFlag = (args: readonly string[], ...names: string[]) => args.some((arg) => names.some((name) => arg === name || arg.startsWith(`${name}=`)));

function positionals(args: readonly string[], valueFlags: ReadonlySet<string>): string[] {
  const out: string[] = [];
  for (let i = 0; i < args.length; i += 1) {
    if (valueFlags.has(args[i])) i += 1;
    else if (!args[i].startsWith("-") || args[i] === "-") out.push(args[i]);
  }
  return out;
}

function sedOnlyPrints(args: readonly string[]): boolean {
  if (shortFlag(args, /[if]/i) || args.some((arg) => /^--(?:i|f)/.test(arg))) return false;
  return !args.filter((arg) => !/^-[a-z]$/i.test(arg)).some((arg) => /(?:^|[^a-z\\])[ew](?:\s|$)/i.test(arg) || /s(\W).*\1.*\1\w*[ew]/i.test(arg));
}

export function steersProgram(assignment: string): boolean {
  const at = assignment.indexOf("=");
  return STEERING_ENV.test(assignment.slice(0, at)) && !HARMLESS_ENV_VALUES.has(assignment.slice(at + 1));
}

export function onlyReads(name: string, args: readonly string[]): boolean {
  switch (name) {
    case "find":
      return !args.some((arg) => FIND_WRITERS.has(arg));
    case "sed":
      return sedOnlyPrints(args);
    case "sort":
      return !longFlag(args, "--output", "--compress-program") && !shortFlag(args.filter((arg) => !SORT_OBJECT_FLAGS.has(arg.toLowerCase())), /o/);
    case "tree":
    case "less":
    case "more":
      return !shortFlag(args, /o/i) && !longFlag(args, "--log-file", "--LOG-FILE");
    case "rg":
      return !longFlag(args, "--pre", "--hostname-bin");
    case "file":
      return !shortFlag(args, /C/) && !longFlag(args, "--compile");
    case "env":
      return args.length === 0;
    case "date":
      return !longFlag(args, "--set") && !shortFlag(args, /s/) && positionals(args, DATE_VALUE_FLAGS).every((arg) => arg.startsWith("+") || arg.toLowerCase() === "/t");
    case "hostname":
      return args.every((arg) => HOSTNAME_QUERIES.has(arg));
    case "uniq":
      return positionals(args, UNIQ_VALUE_FLAGS).length < 2;
    default:
      return true;
  }
}

export function gitOnlyReads(verb: string, args: readonly string[]): boolean {
  if (longFlag(args, "--output", "--ext-diff")) return false;
  return verb !== "remote" || args.length === 0 || GIT_REMOTE_QUERIES.has(args[0]);
}
