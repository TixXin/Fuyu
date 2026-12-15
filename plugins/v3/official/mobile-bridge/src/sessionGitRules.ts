export const GIT_MAX_FILES = 200;
export const GIT_DIFF_DEFAULT_LINES = 200;
export const GIT_DIFF_MAX_LINES = 400;
export const GIT_MAX_FILE_BYTES = 512 * 1024;
export const GIT_MAX_DIFF_BYTES = 1024 * 1024;
export const GIT_MAX_STATUS_BYTES = 2 * 1024 * 1024;
export const GIT_TIMEOUT_MS = 5_000;
export const GIT_BINARY_PROBE_BYTES = 8 * 1024;

export type GitFileStatus = "modified" | "added" | "deleted" | "renamed" | "copied" | "untracked" | "unmerged";
export type GitDiffReason = "sensitive" | "binary" | "too-large" | "not-changed" | "not-repo" | "not-found";
export type ReadOnlyGitSubcommand = "rev-parse" | "status" | "diff";

export interface GitChangedFile {
  path: string;
  oldPath?: string;
  status: GitFileStatus;
  staged?: boolean;
  unstaged?: boolean;
  added: number | null;
  removed: number | null;
  binary?: boolean;
  sensitive?: boolean;
  tooLarge?: boolean;
  sizeBytes?: number;
}

export interface SessionGitStatusAnswer {
  provider: string;
  sessionId: string;
  isGitRepo: boolean;
  branch?: string;
  detached?: boolean;
  files: GitChangedFile[];
  totalFiles: number;
  truncated?: boolean;
  totalAdded: number;
  totalRemoved: number;
}

export interface GitDiffLine {
  kind: "add" | "del" | "context" | "hunk" | "meta";
  text: string;
  oldLine?: number;
  newLine?: number;
}

export interface SessionGitDiffAnswer {
  provider: string;
  sessionId: string;
  path: string;
  status?: GitFileStatus;
  added?: number | null;
  removed?: number | null;
  blocked?: GitDiffReason;
  lines: GitDiffLine[];
  cursor: number;
  nextCursor: number | null;
  hasMore: boolean;
  totalLines: number;
  truncated?: boolean;
  sizeBytes?: number;
}

const ALLOWED_SUBCOMMANDS = new Set<string>(["rev-parse", "status", "diff"]);
const SAFE_BASE_ENV = [
  "PATH", "Path", "PATHEXT", "SystemRoot", "SYSTEMROOT", "WINDIR", "COMSPEC",
  "TEMP", "TMP", "TMPDIR", "HOME", "USERPROFILE", "HOMEDRIVE", "HOMEPATH",
  "LANG", "LC_ALL", "LC_CTYPE",
];

const CONTROL_CHARS = /[\u0000-\u001f\u007f]/;
const WIN_DRIVE = /^[A-Za-z]:/;

const SENSITIVE_EXTENSIONS = new Set([
  ".pem", ".key", ".p8", ".p12", ".pfx", ".crt", ".cer", ".der", ".jks",
  ".keystore", ".truststore", ".kdbx", ".ovpn", ".ppk", ".gpg", ".pgp",
  ".age", ".env", ".secret", ".secrets",
]);

const SENSITIVE_EXACT_NAMES = new Set([
  ".env", ".npmrc", ".pypirc", ".netrc", "_netrc", ".htpasswd", ".pgpass",
  ".my.cnf", ".dockercfg", ".git-credentials", "id_rsa", "id_ed25519",
  "id_ecdsa", "id_dsa", "authorized_keys", "master.key", "credentials.yml.enc",
  "local.properties", "keystore.properties", "google-services.json",
  "googleservice-info.plist", "service-account.json", "service_account.json",
]);

const SENSITIVE_DIRS = new Set([".ssh", ".gnupg", ".aws"]);

const CONFIG_DATA_EXTENSIONS = new Set([
  "", ".json", ".yml", ".yaml", ".toml", ".ini", ".cfg", ".conf", ".config",
  ".properties", ".txt", ".xml", ".plist", ".csv", ".cnf",
]);

const SECRET_TOKEN_SEQUENCES: readonly (readonly string[])[] = [
  ["token"], ["secret"], ["password"], ["passwd"], ["apikey"], ["api", "key"],
  ["authorization"], ["cookie"], ["credential"], ["private", "key"],
  ["access", "key"], ["device", "key"], ["client", "secret"],
  ["service", "account"], ["keystore"], ["vault"], ["auth"],
];

export function gitError(code: string, message: string): Error {
  return Object.assign(new Error(message), { code });
}

export function validateRelativeRepoPath(raw: unknown): string {
  if (typeof raw !== "string") throw gitError("BAD_PARAMS", "path must be a string");
  if (raw.length === 0 || raw.length > 512) throw gitError("BAD_PARAMS", "path length out of range");
  if (raw.trim() !== raw || CONTROL_CHARS.test(raw)) throw gitError("BAD_PARAMS", "path contains invalid characters");
  if (raw.includes("\\")) throw gitError("BAD_PARAMS", "path must use forward slashes");
  if (raw.startsWith("/") || raw.endsWith("/") || WIN_DRIVE.test(raw)) throw gitError("BAD_PARAMS", "path must be relative");
  if (raw.startsWith("-")) throw gitError("BAD_PARAMS", "path must not start with dash");
  const segments = raw.split("/");
  for (const segment of segments) {
    if (!segment || segment === "." || segment === "..") {
      throw gitError("BAD_PARAMS", "path must not contain traversal segments");
    }
  }
  if (segments[0].toLowerCase() === ".git") {
    throw gitError("BAD_PARAMS", "git metadata paths are not allowed");
  }
  return raw;
}

function splitNameTokens(stem: string): string[] {
  const expanded = stem.replace(/([a-z0-9])([A-Z])/g, "$1_$2").toLowerCase();
  return expanded.split(/[^a-z0-9]+/).filter(Boolean);
}

function matchesSecretWords(tokens: readonly string[]): boolean {
  const singular = tokens.map((part) => (part.length > 3 && part.endsWith("s") ? part.slice(0, -1) : part));
  return SECRET_TOKEN_SEQUENCES.some((seq) =>
    [tokens, singular].some((list) =>
      list.some((_, idx) => seq.every((piece, offset) => list[idx + offset] === piece)),
    ),
  );
}

export function isSensitiveFilePath(repoRelPath: string): boolean {
  const normalized = repoRelPath.replace(/\\/g, "/");
  const segments = normalized.split("/").filter(Boolean);
  if (segments.length === 0) return false;
  for (let i = 0; i < segments.length - 1; i += 1) {
    if (SENSITIVE_DIRS.has(segments[i].toLowerCase())) return true;
  }
  const base = segments[segments.length - 1];
  const lower = base.toLowerCase();
  if (SENSITIVE_EXACT_NAMES.has(lower)) return true;
  if (lower === ".env" || lower.startsWith(".env.") || lower.endsWith(".env")) return true;
  const dot = lower.lastIndexOf(".");
  const ext = dot > 0 ? lower.slice(dot) : "";
  if (ext && SENSITIVE_EXTENSIONS.has(ext)) return true;
  if (CONFIG_DATA_EXTENSIONS.has(ext)) {
    const stem = dot > 0 ? base.slice(0, dot) : base;
    if (matchesSecretWords(splitNameTokens(stem))) return true;
  }
  return false;
}

export function sanitizeGitEnv(source: Record<string, string | undefined>): Record<string, string> {
  const out: Record<string, string> = {};
  for (const key of SAFE_BASE_ENV) {
    const value = source[key];
    if (typeof value === "string") out[key] = value;
  }
  out.GIT_TERMINAL_PROMPT = "0";
  out.GIT_OPTIONAL_LOCKS = "0";
  out.GIT_CONFIG_NOSYSTEM = "1";
  out.GIT_PAGER = "cat";
  out.NO_COLOR = "1";
  return out;
}

export function buildReadOnlyGitArgs(subcommand: ReadOnlyGitSubcommand, rest: readonly string[]): string[] {
  if (!ALLOWED_SUBCOMMANDS.has(subcommand)) {
    throw gitError("FORBIDDEN", `git subcommand ${String(subcommand)} is not allowed`);
  }
  const prefix = [
    "--no-pager",
    "-c", "core.hooksPath=",
    "-c", "core.fsmonitor=false",
    "-c", "core.untrackedCache=false",
    "-c", "core.quotepath=false",
    "-c", "core.pager=cat",
    "-c", "diff.external=",
    "-c", "diff.mnemonicPrefix=false",
    "-c", "color.ui=never",
    "-c", "credential.helper=",
  ];
  if (subcommand === "diff") {
    return [...prefix, "diff", "--no-ext-diff", "--no-textconv", ...rest];
  }
  return [...prefix, subcommand, ...rest];
}
