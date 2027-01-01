import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { classifyNextScope, formatNextOutputs, isNextCode } from "./next-scope.mjs";

const CI_WORKFLOW = ".github/workflows/ci.yml";

const FULL_CI_FILES = new Set([
  CI_WORKFLOW,
  "scripts/ci/scope.mjs",
]);

const DOC_ONLY_EXCEPTIONS_IN_RUST = new Set([
  "src/desktop/tauri/AGENTS.md",
]);

const RUST_EXACT_FILES = new Set([
  "rust-toolchain.toml",
  "src/desktop/ui/features/builtins.json",
  "packages/plugin-base/src/app/renamed-builtins.json",
  "packages/plugin-base/test/fixtures/proxy-bypass.json",
  "packages/plugin-base/test/fixtures/switch-recovery.json",
  "scripts/ci/windows-release-smoke.ps1",
  "tests/fixtures/plugin-config-keys.json",
]);

const RUST_PREFIXES = [
  "src/desktop/tauri/",
  ".cargo/",
  "plugins/",
  "packages/plugin-base/src/client/shims/",
  "packages/vscode-extension/",
  "src/desktop/ui/assets/sounds/thumb-piano/",
];

const MACOS_RUST_EXACT_FILES = new Set([
  "rust-toolchain.toml",
]);

const MACOS_RUST_PREFIXES = [
  "src/desktop/tauri/src/macos/",
  "src/desktop/tauri/crates/",
  "src/desktop/tauri/capabilities/",
  ".cargo/",
];

const MACOS_RUST_FILE_RE = /(?:^|\/)(?:Cargo\.(?:toml|lock)|build\.rs|tauri(?:\.[^/]+)?\.conf\.json)$|(?:_macos|_unsupported|\/unsupported)\.rs$/;

const MACOS_CFG_RE = /target_os\s*=\s*"macos"|not\s*\(\s*windows\s*\)|target_family\s*=\s*"unix"|cfg(?:_attr)?\s*\([^)]*\bunix\b/;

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
  "package.json",
  "pnpm-lock.yaml",
  "pnpm-workspace.yaml",
  "scripts/regression/run-regression.mjs",
  "scripts/build/settings-search-index.mjs",
]);

const REGRESSION_PREFIXES = [
  "src/desktop/ui/",
  "tests/regression/",
  "packages/",
  "plugins/",
  "vendor/",
  "scripts/heavy/",
  "scripts/plugins-v3/",
  "scripts/regression/",
];

const MOBILE_PREFIXES = [
  "src/mobile/",
  "packages/mobile-client/",
];

const MAX_PR_FILES = 3000;
const MAX_COMPARE_FILES = 300;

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

export function isCommentOnlyPatch(patch) {
  if (typeof patch !== "string") return false;
  const changed = patch
    .replace(/\r\n/g, "\n")
    .split("\n")
    .filter((line) => line.startsWith("+") || line.startsWith("-"))
    .map((line) => line.slice(1).trim());
  return changed.length > 0 && changed.every((line) => line === "" || (line.startsWith("#") && !line.includes("${{")));
}

export function isRustInput(file) {
  if (DOC_ONLY_EXCEPTIONS_IN_RUST.has(file)) return false;
  if (RUST_EXACT_FILES.has(file)) return true;
  return RUST_PREFIXES.some((prefix) => file.startsWith(prefix));
}

export function hasMacosCfg(source) {
  return typeof source === "string" && MACOS_CFG_RE.test(source);
}

function defaultReadFile(root) {
  return (file) => {
    try {
      return readFileSync(path.join(root, file), "utf8");
    } catch {
      return null;
    }
  };
}

export function isMacosRustInput(file, readFile = defaultReadFile(process.cwd())) {
  if (isFullCiTrigger(file)) return true;
  if (DOC_ONLY_EXCEPTIONS_IN_RUST.has(file) || file.startsWith("src/fuyu/")) return false;
  if (MACOS_RUST_EXACT_FILES.has(file)) return true;
  if (MACOS_RUST_PREFIXES.some((prefix) => file.startsWith(prefix))) return true;
  if (MACOS_RUST_FILE_RE.test(file)) return true;
  if (file.startsWith("src/desktop/tauri/src/win32/")) return false;
  if (file.endsWith(".rs")) {
    const content = readFile(file);
    if (content === null) return true;
    return hasMacosCfg(content);
  }
  return false;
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
  if (/^scripts\/regression\/regression-[^/]+\.mjs$/.test(file)) return true;
  return REGRESSION_PREFIXES.some((prefix) => file.startsWith(prefix));
}

export function isMobileInput(file) {
  if (isFullCiTrigger(file)) return true;
  return MOBILE_PREFIXES.some((prefix) => file.startsWith(prefix));
}

export function fullCiScope() {
  return { docs: false, frontend: true, regression: true, rust: true, rustMacos: true, mobile: true };
}

function docsOnlyScope() {
  return { docs: true, frontend: false, regression: false, rust: false, rustMacos: false, mobile: false };
}

function cannotTell(all, event) {
  if (event !== "pull_request" && event !== "merge_group" && event !== "push") return true;
  if (all.length === 0) return true;
  if (event === "pull_request" && all.length >= MAX_PR_FILES) return true;
  return (event === "merge_group" || event === "push") && all.length >= MAX_COMPARE_FILES;
}

function nextOnlyScope(files) {
  return { ...docsOnlyScope(), docs: files.some((file) => file.endsWith(".md") || file.startsWith("docs/")) };
}

export function classifyCiScope(files, options = {}) {
  const event = options.event ?? "pull_request";
  const all = normalizeChangedFiles(files);
  if (cannotTell(all, event)) return fullCiScope();
  const normalized = isCommentOnlyPatch(options.ciPatch) ? all.filter((file) => file !== CI_WORKFLOW) : all;
  if (normalized.length === 0) return docsOnlyScope();
  if (normalized.some(isFullCiTrigger)) return fullCiScope();
  if (normalized.every(isDocsOnlyFile)) return docsOnlyScope();
  if (normalized.some(isNextCode) && normalized.every((file) => isNextCode(file) || isDocsOnlyFile(file))) return nextOnlyScope(normalized);
  const readFile = options.readFile ?? defaultReadFile(options.root ?? process.cwd());
  const rust = normalized.some(isRustInput);
  return {
    docs: false,
    frontend: true,
    regression: normalized.some(isRegressionInput),
    rust,
    rustMacos: rust && normalized.some((file) => isMacosRustInput(file, readFile)),
    mobile: normalized.some(isMobileInput),
  };
}

export function classifyNext(files, options = {}) {
  const all = normalizeChangedFiles(files);
  const reallyFull = (file) => isFullCiTrigger(file) && !(file === CI_WORKFLOW && isCommentOnlyPatch(options.ciPatch));
  const full = cannotTell(all, options.event ?? "pull_request") || all.some(reallyFull);
  return classifyNextScope(all, { ...options, full });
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
    ok(scope.mobile, results.mobile) &&
    ok(scope.next, results.next ?? "skipped") &&
    ok(scope.nextApp, results.nextApp ?? "skipped") &&
    ok(scope.nextAppMacos, results.nextAppMacos ?? "skipped") &&
    ok(scope.nextPage, results.nextPage ?? "skipped") &&
    ok(scope.rustMacos && !macVerified, results.rustMacos)
  );
}

export function formatGithubOutputs(scope) {
  return [
    `docs=${scope.docs}`,
    `frontend=${scope.frontend}`,
    `regression=${scope.regression}`,
    `rust=${scope.rust}`,
    `rust_macos=${scope.rustMacos}`,
    `mobile=${scope.mobile}`,
  ].join("\n");
}

function parseArgs(argv) {
  let event = "pull_request";
  let filesPath = "";
  let ciPatchPath = "";
  let root = process.cwd();
  for (let i = 0; i < argv.length; i += 1) {
    if (argv[i] === "--event" && argv[i + 1]) {
      event = argv[i + 1];
      i += 1;
    } else if (argv[i] === "--files" && argv[i + 1]) {
      filesPath = argv[i + 1];
      i += 1;
    } else if (argv[i] === "--ci-patch" && argv[i + 1]) {
      ciPatchPath = argv[i + 1];
      i += 1;
    } else if (argv[i] === "--root" && argv[i + 1]) {
      root = argv[i + 1];
      i += 1;
    }
  }
  return { event, filesPath, ciPatchPath, root };
}

function main(argv) {
  const { event, filesPath, ciPatchPath, root } = parseArgs(argv);
  let lines = [];
  if (filesPath) {
    try {
      lines = readFileSync(filesPath, "utf8").split(/\r?\n/);
    } catch {
      lines = [];
    }
  }
  let ciPatch = null;
  if (ciPatchPath) {
    try {
      ciPatch = readFileSync(ciPatchPath, "utf8");
    } catch {
      ciPatch = null;
    }
  }
  const scope = classifyCiScope(lines, { event, root, ciPatch });
  const next = classifyNext(lines, { event, root, ciPatch });
  process.stdout.write(`${formatGithubOutputs(scope)}\n${formatNextOutputs(next)}\n`);
  return 0;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  process.exit(main(process.argv.slice(2)));
}
