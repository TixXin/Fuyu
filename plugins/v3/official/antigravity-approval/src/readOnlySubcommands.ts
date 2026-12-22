import { longFlag, readsEnvironment } from "./readOnlyArgs.ts";

interface GlobalFlags {
  values: ReadonlySet<string>;
  switches: ReadonlySet<string>;
}

interface Program {
  verbs: ReadonlySet<string>;
  globals: GlobalFlags;
  reads: (verb: string, args: readonly string[], all: readonly string[]) => boolean;
}

const flags = (values: string[], switches: string[] = []): GlobalFlags => ({ values: new Set(values), switches: new Set(switches) });

const GIT_REMOTE_NAME = /^\w[\w.-]*$/;
const GIT_REMOTE_FLAGS: Record<string, ReadonlySet<string>> = {
  show: new Set(["-n"]),
  "get-url": new Set(["--push", "--all"]),
};

const GH_TOPICS = new Set([
  "auth", "cache", "codespace", "config", "extension", "gist", "gpg-key", "issue", "label", "org", "pr", "project", "release", "repo",
  "ruleset", "run", "secret", "ssh-key", "variable", "workflow",
]);
const GH_ACTIONS = new Set(["list", "view", "status", "diff", "checks"]);

const PACKAGE_FLAGS = new Set([
  "--json", "--depth", "--all", "-a", "--long", "-l", "--parseable", "-p", "--global", "-g", "--prod", "--production", "-P", "--dev", "-D",
  "--recursive", "-r", "--only-projects", "--filter", "-F", "--dir", "-C", "--omit", "--include", "--workspace", "-w", "--workspaces", "--ws",
  "--silent", "-s", "--color", "--no-color", "--loglevel", "--prefix", "--cwd", "--pattern",
]);
const REGISTRY_WORD = /^(?:@[\w.-]+\/)?[\w.-]+(?:@[\w.^~<>=*+-]+)?$/;

const CARGO_FLAGS = new Set([
  "-d", "--duplicates", "-i", "--invert", "-p", "--package", "--depth", "--prefix", "-e", "--edges", "-f", "--format", "-F", "--features",
  "--all-features", "--no-default-features", "--target", "--workspace", "--no-dedupe", "--format-version", "--no-deps", "--filter-platform",
  "--limit", "--charset", "-q", "--quiet", "-v", "--verbose", "--color", "--manifest-path", "--offline", "--locked", "--frozen",
]);

const GIT_READERS: Record<string, (args: readonly string[]) => boolean> = {
  remote: remoteOnlyReads,
  branch: (args) => args.every((arg) => (!arg.startsWith("-") && args.includes("--list")) || /^-[arv]+$/.test(arg) || ["--all", "--remotes", "--verbose", "--list", "--show-current", "--no-color"].includes(arg)),
  tag: (args) => {
    const listing = args.includes("-l") || args.includes("--list");
    return args.every((arg) => (arg.startsWith("-") ? /^(?:-l|--list|-n\d*|--(?:sort|format|contains|no-contains|merged|no-merged|points-at)(?:=.*)?)$/.test(arg) : listing));
  },
  stash: (args) => args[0] === "list" || args[0] === "show",
  "cat-file": (args) => /^-[ptse]$/.test(args[0] ?? "") && args.slice(1).every((arg) => !arg.startsWith("-")),
  grep: (args) => !longFlag(args, "--open-files-in-pager") && !args.some((arg) => /^-[^-]*O/.test(arg)),
  reflog: (args) => !args.some((arg) => ["expire", "delete", "drop", "write"].includes(arg)),
  worktree: (args) => args[0] === "list" && args.slice(1).every((arg) => ["--porcelain", "-v", "--verbose", "-z"].includes(arg)),
  config: configOnlyReads,
};
const CONFIG_SCOPES = new Set(["--global", "--local", "--system", "--worktree", "--show-origin", "--show-scope", "-z", "--null", "--includes"]);
const SECRET_SETTING = /extraheader|token|passw|secret|credential/i;

const KUBECTL_SECRETS = /(?:^|[,/])secrets?(?:[.,/]|$)/i;
const KUBECTL_REDIRECTS = ["--cache-dir", "--kubeconfig", "--server", "--insecure-skip-tls-verify", "--token", "--user", "--cluster"];

const flagName = (arg: string) => arg.split("=", 1)[0];
const onlyKnownFlags = (args: readonly string[], known: ReadonlySet<string>) => args.every((arg) => !arg.startsWith("-") || known.has(flagName(arg)));

function gitOnlyReads(verb: string, args: readonly string[]): boolean {
  if (longFlag(args, "--output", "--ext-diff")) return false;
  return !Object.hasOwn(GIT_READERS, verb) || GIT_READERS[verb](args);
}

function configOnlyReads(args: readonly string[]): boolean {
  const [action = "", ...rest] = args.filter((arg) => !CONFIG_SCOPES.has(arg));
  return (action === "--get" || action === "--get-all") && rest.length > 0 && rest.every((arg) => !arg.startsWith("-") && !SECRET_SETTING.test(arg));
}

function remoteOnlyReads(args: readonly string[]): boolean {
  const rest = args.filter((arg) => arg !== "-v" && arg !== "--verbose");
  if (rest.length === 0) return true;
  const allowed = Object.hasOwn(GIT_REMOTE_FLAGS, rest[0]) ? GIT_REMOTE_FLAGS[rest[0]] : null;
  return allowed !== null && rest.slice(1).every((arg) => allowed.has(arg) || GIT_REMOTE_NAME.test(arg));
}

function packagesOnlyRead(verb: string, args: readonly string[]): boolean {
  if (!onlyKnownFlags(args, PACKAGE_FLAGS)) return false;
  return (verb !== "view" && verb !== "info") || args.every((arg) => arg.startsWith("-") || REGISTRY_WORD.test(arg));
}

function cargoOnlyReads(verb: string, args: readonly string[], all: readonly string[]): boolean {
  return onlyKnownFlags(args, CARGO_FLAGS) && (verb === "search" || all.includes("--locked") || all.includes("--frozen"));
}

const PROGRAMS: Record<string, Program> = {
  git: {
    verbs: new Set(["status", "diff", "log", "show", "blame", "rev-parse", "ls-files", "remote", "describe", "shortlog", "branch", "tag", "stash", "rev-list", "ls-tree", "cat-file", "merge-base", "grep", "reflog", "worktree", "config"]),
    globals: flags(
      ["-C", "--git-dir", "--work-tree", "--namespace"],
      ["--no-pager", "-P", "--paginate", "-p", "--bare", "--no-replace-objects", "--literal-pathspecs", "--glob-pathspecs", "--noglob-pathspecs", "--icase-pathspecs", "--no-optional-locks"],
    ),
    reads: gitOnlyReads,
  },
  npm: {
    verbs: new Set(["ls", "list", "view", "info", "outdated", "why", "explain"]),
    globals: flags(["--prefix", "-w", "--workspace", "--loglevel"], ["--silent", "-s", "--workspaces", "--ws", "--json"]),
    reads: packagesOnlyRead,
  },
  pnpm: {
    verbs: new Set(["ls", "list", "why", "outdated"]),
    globals: flags(["-C", "--dir", "-F", "--filter"], ["--silent", "-s", "--offline"]),
    reads: packagesOnlyRead,
  },
  yarn: {
    verbs: new Set(["info", "why"]),
    globals: flags(["--cwd"], ["--silent", "-s", "--json"]),
    reads: packagesOnlyRead,
  },
  docker: {
    verbs: new Set(["ps", "images", "version", "info", "inspect", "logs"]),
    globals: flags(["-H", "--host", "-c", "--context", "-l", "--log-level"], ["-D", "--debug", "--tls", "--tlsverify"]),
    reads: (_verb, args, all) => {
      const before = all.slice(0, all.length - args.length - 1);
      return (
        !args.some((arg) => /^(?:-H|--host|--config)/.test(arg)) &&
        before.every((arg, index) => !/^(?:-H|--host)/.test(arg) || /^(?:unix|npipe):/.test(arg.includes("=") ? arg.slice(arg.indexOf("=") + 1) : before[index + 1]))
      );
    },
  },
  cargo: {
    verbs: new Set(["tree", "metadata", "search"]),
    globals: flags(["--manifest-path", "--color"], ["--quiet", "-q", "--verbose", "-v", "--offline", "--frozen", "--locked"]),
    reads: cargoOnlyReads,
  },
  kubectl: {
    verbs: new Set(["get", "describe", "logs", "version"]),
    globals: flags(["-n", "--namespace", "--context", "--request-timeout"]),
    reads: (verb, args) =>
      !args.some((arg) => KUBECTL_REDIRECTS.includes(flagName(arg)) || /^-[AwRL]*s/.test(arg)) &&
      (verb === "logs" || !args.some((arg) => KUBECTL_SECRETS.test(arg) || ["--raw", "--filename", "--kustomize"].includes(flagName(arg)) || /^-[AwRL]*[fk]/.test(arg))),
  },
};

function afterGlobals(args: readonly string[], globals: GlobalFlags): readonly string[] {
  let index = 0;
  while (index < args.length && args[index].startsWith("-")) {
    const arg = args[index];
    if (globals.switches.has(arg)) index += 1;
    else if (globals.values.has(arg)) index += 2;
    else if (arg.includes("=") && globals.values.has(flagName(arg))) index += 1;
    else return [];
  }
  return args.slice(index);
}

function ghOnlyReads(args: readonly string[]): boolean {
  const [topic = "", action = "", ...rest] = afterGlobals(args, flags(["-R", "--repo", "--hostname"]));
  if (topic === "status") return true;
  if (!GH_TOPICS.has(topic) || !GH_ACTIONS.has(action)) return false;
  if (topic === "auth" && rest.some((arg) => /^-[^-]*t/.test(arg) || flagName(arg) === "--show-token")) return false;
  const picksWorkflow = topic === "run" && action === "list";
  return !rest.some((arg) => flagName(arg) === "--web" || (!picksWorkflow && /^-\w*w/.test(arg)) || readsEnvironment(arg));
}

export function subcommandOnlyReads(name: string, args: readonly string[]): boolean | null {
  if (name === "gh") return ghOnlyReads(args);
  if (!Object.hasOwn(PROGRAMS, name)) return null;
  const program = PROGRAMS[name];
  const [verb, ...rest] = afterGlobals(args, program.globals);
  return verb !== undefined && program.verbs.has(verb) && program.reads(verb, rest, args);
}
