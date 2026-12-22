const DISPLAY_VARIABLES = new Set([
  "LANG", "LANGUAGE", "TZ", "TERM", "COLUMNS", "LINES", "NO_COLOR", "FORCE_COLOR", "CLICOLOR", "CLICOLOR_FORCE", "CI", "DEBUG", "NODE_ENV",
  "RUST_LOG", "RUST_BACKTRACE", "GIT_OPTIONAL_LOCKS", "GIT_TERMINAL_PROMPT", "GH_PROMPT_DISABLED", "GH_NO_UPDATE_NOTIFIER", "NO_UPDATE_NOTIFIER",
]);
const PAGER_VARIABLES = new Set(["PAGER", "GIT_PAGER", "GH_PAGER"]);

const LONG = ["--version"];
const VERSION_QUERIES: Record<string, readonly string[]> = {
  node: ["--version", "-v"],
  npm: ["--version", "-v"],
  pnpm: ["--version", "-v"],
  bun: ["--version", "-v"],
  deno: ["--version", "-V"],
  python: ["--version", "-V"],
  python3: ["--version", "-V"],
  pip: ["--version", "-V"],
  pip3: ["--version", "-V"],
  uv: ["--version", "-V"],
  ruby: LONG,
  perl: LONG,
  php: LONG,
  bash: LONG,
  zsh: LONG,
  pwsh: LONG,
  git: ["--version", "version"],
  gh: ["--version", "version"],
  docker: ["--version", "-v"],
  cargo: ["--version", "-V"],
  rustc: ["--version", "-V"],
  rustup: ["--version", "-V"],
  go: ["version"],
  java: ["--version", "-version"],
  javac: ["--version", "-version"],
  swift: LONG,
  xcodebuild: ["-version"],
  gcc: LONG,
  "g++": LONG,
  clang: LONG,
  "clang++": LONG,
  cmake: LONG,
  make: LONG,
  ninja: LONG,
  tsc: ["--version", "-v"],
  jq: ["--version", "-V"],
  rg: ["--version", "-V"],
  curl: ["--version", "-V"],
  ssh: ["-V"],
  openssl: ["version"],
  ffmpeg: ["-version"],
  sqlite3: LONG,
  psql: ["--version", "-V"],
};

export function isHarmlessAssignment(assignment: string): boolean {
  const at = assignment.indexOf("=");
  const name = assignment.slice(0, at);
  const value = assignment.slice(at + 1);
  if (PAGER_VARIABLES.has(name)) return value === "" || value === "cat";
  return DISPLAY_VARIABLES.has(name) || /^LC_[A-Z]+$/.test(name);
}

export function isPlainVersionQuery(name: string, args: readonly string[]): boolean {
  return args.length === 1 && Object.hasOwn(VERSION_QUERIES, name) && VERSION_QUERIES[name].includes(args[0]);
}
