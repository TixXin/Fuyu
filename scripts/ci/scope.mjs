import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const FULL_CI_FILES = new Set([
  ".github/workflows/ci.yml",
  "scripts/ci/scope.mjs",
]);

const DOC_ONLY_EXCEPTIONS_IN_RUST = new Set([
  "src-tauri/AGENTS.md",
]);

const RUST_EXACT_FILES = new Set([
  "rust-toolchain.toml",
  "src/features/builtins.json",
  "scripts/ci/windows-release-smoke.ps1",
]);

const RUST_PREFIXES = [
  "src-tauri/",
  ".cargo/",
  "plugins/",
  "packages/plugin-base/src/client/shims/",
  "packages/vscode-extension/",
];

const FRONTEND_CHECKED_DOCS = new Set([
  "docs/plugins/services-and-slots.md",
  "docs/plugins/errors.md",
  "docs/releases/v0.3.9-beta.1.md",
  "docs/releases/v0.2.14.md",
]);

const FRONTEND_CHECKED_DOC_PREFIXES = [
  "docs/plugins/.vitepress/",
  "docs/assets/community/",
  "docs/assets/readme/island-",
];

const REGRESSION_EXACT_FILES = new Set([
  "index.html",
  "package.json",
  "pnpm-lock.yaml",
  "pnpm-workspace.yaml",
  "scripts/run-regression.mjs",
  "scripts/settings-search-index.mjs",
]);

const REGRESSION_PREFIXES = [
  "src/",
  "tests/regression/",
  "packages/",
  "plugins/",
  "vendor/",
  "scripts/heavy/",
  "scripts/plugins-v3/",
  "scripts/regression/",
];

const MAX_PR_FILES = 3000;
const MAX_MERGE_GROUP_FILES = 300;

export function normalizeChangedFiles(files) {
  if (!Array.isArray(files)) return [];
  const seen = new Set();
  const normalized = [];
  for (const raw of files) {
    if (typeof raw !== "string") continue;
    const cleaned = raw.trim().replace(/\\/g, "/").replace(/^\.\//, "");
    if (!cleaned || seen.has(cleaned)) continue;
    seen.add(cleaned);
    normalized.push(cleaned);
  }
  return normalized;
}

export function isFullCiTrigger(file) {
  return FULL_CI_FILES.has(file);
}

export function isRustInput(file) {
  if (DOC_ONLY_EXCEPTIONS_IN_RUST.has(file)) return false;
  if (RUST_EXACT_FILES.has(file)) return true;
  return RUST_PREFIXES.some((prefix) => file.startsWith(prefix));
}

export function isFrontendCheckedDoc(file) {
  if (FRONTEND_CHECKED_DOCS.has(file)) return true;
  return FRONTEND_CHECKED_DOC_PREFIXES.some((prefix) => file.startsWith(prefix));
}

export function isDocsOnlyFile(file) {
  if (DOC_ONLY_EXCEPTIONS_IN_RUST.has(file)) return true;
  if (isFullCiTrigger(file) || isRustInput(file) || isFrontendCheckedDoc(file)) return false;
  return file.startsWith("docs/") || file.endsWith(".md");
}

export function isRegressionInput(file) {
  if (isFullCiTrigger(file)) return true;
  if (isDocsOnlyFile(file) || file.startsWith("packages/vscode-extension/")) return false;
  if (REGRESSION_EXACT_FILES.has(file)) return true;
  if (/^(vite\.config\.|tsconfig[^/]*\.json$)/.test(file)) return true;
  if (/^scripts\/regression-[^/]+\.mjs$/.test(file)) return true;
  return REGRESSION_PREFIXES.some((prefix) => file.startsWith(prefix));
}

export function fullCiScope() {
  return { docs: false, frontend: true, regression: true, rust: true };
}

export function classifyCiScope(files, options = {}) {
  const event = options.event ?? "pull_request";
  if (event !== "pull_request" && event !== "merge_group") return fullCiScope();
  const normalized = normalizeChangedFiles(files);
  if (normalized.length === 0) return fullCiScope();
  if (event === "pull_request" && normalized.length >= MAX_PR_FILES) return fullCiScope();
  if (event === "merge_group" && normalized.length >= MAX_MERGE_GROUP_FILES) return fullCiScope();
  if (normalized.some(isFullCiTrigger)) return fullCiScope();
  if (normalized.every(isDocsOnlyFile)) {
    return { docs: true, frontend: false, regression: false, rust: false };
  }
  return {
    docs: false,
    frontend: true,
    regression: normalized.some(isRegressionInput),
    rust: normalized.some(isRustInput),
  };
}

export function evaluateCheckGate(scope, results, options = {}) {
  if (results.scope !== "success") return false;
  const macVerified = Boolean(options.macVerified);
  const ok = (want, actual) => (want ? actual === "success" : actual === "skipped" || actual === "success");
  return (
    ok(scope.docs, results.docs) &&
    ok(scope.frontend, results.frontend) &&
    ok(scope.regression, results.regression) &&
    ok(scope.rust, results.rust) &&
    ok(scope.rust && !macVerified, results.rustMacos)
  );
}

export function formatGithubOutputs(scope) {
  return [
    `docs=${scope.docs}`,
    `frontend=${scope.frontend}`,
    `regression=${scope.regression}`,
    `rust=${scope.rust}`,
  ].join("\n");
}

function parseArgs(argv) {
  let event = "pull_request";
  let filesPath = "";
  for (let i = 0; i < argv.length; i += 1) {
    if (argv[i] === "--event" && argv[i + 1]) {
      event = argv[i + 1];
      i += 1;
    } else if (argv[i] === "--files" && argv[i + 1]) {
      filesPath = argv[i + 1];
      i += 1;
    }
  }
  return { event, filesPath };
}

function main(argv) {
  const { event, filesPath } = parseArgs(argv);
  let lines = [];
  if (filesPath) {
    try {
      lines = readFileSync(filesPath, "utf8").split(/\r?\n/);
    } catch {
      lines = [];
    }
  }
  const scope = classifyCiScope(lines, { event });
  process.stdout.write(`${formatGithubOutputs(scope)}\n`);
  return 0;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  process.exit(main(process.argv.slice(2)));
}
