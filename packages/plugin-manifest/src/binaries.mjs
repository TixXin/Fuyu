import { parseRepository } from "./names.mjs";

export const BINARY_TARGETS = Object.freeze(["win32-x64", "win32-arm64", "darwin-arm64", "darwin-x64", "linux-x64", "linux-arm64"]);
export const BINARY_NAME = /^[a-z][a-z0-9-]{0,31}$/;
export const MAX_BINARIES = 8;
export const BINARY_MAX_BYTES = 256 * 1024 * 1024;
export const BINARY_ARCHIVES = Object.freeze([".zip", ".tar.gz", ".tgz"]);
export const RUNTIMES = Object.freeze(["python"]);
export const PYTHON_VERSION = /^(?:>=|==|~=)?3\.(?:0|[1-9][0-9]?)(?:\.(?:0|[1-9][0-9]{0,2}))?$/;
const SHA256 = /^[0-9a-f]{64}$/;
const FILE = /^[A-Za-z0-9][A-Za-z0-9._+-]{0,199}$/;
const SOURCE = /^https:\/\/github\.com\/([A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?)\/([A-Za-z0-9._-]+)\/releases\/download\/([^/?#\s]+)\/$/;
const PLATFORM_PREFIX = { windows: "win32-", macos: "darwin-", linux: "linux-" };

const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);
const isText = (value) => typeof value === "string" && value.trim() !== "";

export function binaryTarget(platform = process.platform, arch = process.arch) {
  const target = `${platform}-${arch}`;
  return BINARY_TARGETS.includes(target) ? target : null;
}

export function archiveKind(file) {
  const lower = String(file).toLowerCase();
  if (lower.endsWith(".zip")) return "zip";
  if (lower.endsWith(".tar.gz") || lower.endsWith(".tgz")) return "tar.gz";
  return null;
}

export function parseBinarySource(source) {
  const match = typeof source === "string" ? SOURCE.exec(source) : null;
  if (!match) return null;
  const tag = decodeURIComponent(match[3]);
  if (tag === "." || tag === "..") return null;
  return { owner: match[1], repo: match[2].replace(/\.git$/, ""), tag };
}

export function binaryUrl(spec, target) {
  const item = spec?.targets?.[target];
  return item ? `${spec.source}${encodeURIComponent(item.file)}` : null;
}

function safeInnerPath(path) {
  if (!isText(path) || path.length > 260 || path.includes("\\") || path.includes("\0") || path.startsWith("/") || /^[A-Za-z]:/.test(path)) return false;
  return path.split("/").every((part) => part !== "" && part !== "." && part !== "..");
}

function sameRepository(source, repository) {
  const repo = parseRepository(repository);
  if (!repo || repo.host !== "github.com") return false;
  return repo.owner.toLowerCase() === source.owner.toLowerCase() && repo.repo.replace(/\.git$/, "").toLowerCase() === source.repo.toLowerCase();
}

function checkTarget(item, at, check) {
  if (!isObject(item)) return check.error(at, "type", `${at} must be { file, sha256, path? }`);
  if (!isText(item.file) || !FILE.test(item.file)) check.error(`${at}.file`, "binary-path", `${at}.file must be one file name from the release, without "/"`);
  if (typeof item.sha256 !== "string" || !SHA256.test(item.sha256)) check.error(`${at}.sha256`, "binary-sha256", `${at}.sha256 must be 64 lowercase hex digits`);
  const archive = isText(item.file) ? archiveKind(item.file) : null;
  if (archive && item.path === undefined) check.error(`${at}.path`, "binary-path", `${at}.path is required: name the program inside ${item.file}`);
  if (!archive && item.path !== undefined && isText(item.file)) check.error(`${at}.path`, "binary-path", `${at}.path is only for archives (${BINARY_ARCHIVES.join(", ")})`);
  if (item.path !== undefined && !safeInnerPath(item.path)) check.error(`${at}.path`, "binary-path", `${at}.path must be a relative path inside the archive, with "/" and no ".."`);
  check.unknown(item, ["file", "sha256", "path"], `${at}.`);
}

function checkBinary(name, spec, at, repository, check) {
  if (!BINARY_NAME.test(name) || RUNTIMES.includes(name)) {
    check.error(at, "binary-name", `${at}: binary names are 1-32 lowercase letters, digits or "-", start with a letter and are not a runtime (${RUNTIMES.join(", ")})`);
  }
  if (!isObject(spec)) return check.error(at, "type", `${at} must be { source, license, targets }`);
  const source = parseBinarySource(spec.source);
  if (spec.source === undefined) check.error(`${at}.source`, "required", `${at}.source is required`);
  else if (!source) check.error(`${at}.source`, "binary-source", `${at}.source must be https://github.com/<owner>/<repo>/releases/download/<tag>/`);
  else if (!sameRepository(source, repository)) check.error(`${at}.source`, "binary-source", `${at}.source must be a release of this plugin's own repository (package.json repository)`);
  if (!isText(spec.license)) check.error(`${at}.license`, "required", `${at}.license is required (the program's SPDX id)`);
  if (!isObject(spec.targets) || Object.keys(spec.targets).length === 0) {
    check.error(`${at}.targets`, "binary-target", `${at}.targets must list at least one of ${BINARY_TARGETS.join(", ")}`);
  } else {
    for (const [target, item] of Object.entries(spec.targets)) {
      if (!BINARY_TARGETS.includes(target)) check.error(`${at}.targets.${target}`, "binary-target", `${at}.targets.${target}: targets are ${BINARY_TARGETS.join(", ")}`);
      else checkTarget(item, `${at}.targets.${target}`, check);
    }
  }
  check.unknown(spec, ["source", "license", "targets"], `${at}.`);
}

export function checkBinaries(app, pkg, prefix, check) {
  const value = app.binaries;
  const path = `${prefix}binaries`;
  if (value === undefined) return;
  if (!isObject(value)) return check.error(path, "type", `${path} must map binary names to { source, license, targets }`);
  const names = Object.keys(value);
  if (names.length > MAX_BINARIES) check.error(path, "too-many", `${path}: at most ${MAX_BINARIES} binaries`);
  for (const name of names) checkBinary(name, value[name], `${path}.${name}`, pkg.repository, check);
  if (!Array.isArray(app.platforms)) return;
  for (const platform of app.platforms) {
    const prefixOf = PLATFORM_PREFIX[platform];
    if (!prefixOf) continue;
    for (const name of names) {
      const targets = isObject(value[name]?.targets) ? Object.keys(value[name].targets) : [];
      if (!targets.some((target) => target.startsWith(prefixOf))) {
        check.warn(`${path}.${name}.targets`, "binary-platform", `${path}.${name} has no target for ${platform}, which ${prefix}platforms lists: ctx.process.run fails there`);
      }
    }
  }
}

export function requirementsProblems(text) {
  const problems = [];
  const logical = [];
  String(text).replace(/\r/g, "").split("\n").forEach((raw, index) => {
    const last = logical[logical.length - 1];
    if (last?.open) {
      last.text += ` ${raw}`;
      last.open = raw.endsWith("\\");
    } else logical.push({ line: index + 1, text: raw, open: raw.endsWith("\\") });
  });
  for (const { line: at, text: raw } of logical) {
    const line = raw.replace(/\\(?=\s|$)/g, " ").replace(/(^|\s)#.*$/, "").trim();
    if (!line) continue;
    if (line.startsWith("-")) {
      if (!/^--hash[= ]/.test(line)) problems.push({ line: at, reason: "options other than --hash are not accepted" });
      continue;
    }
    if (/(^|\s)(?:git\+|https?:|file:|\.{0,2}\/)/.test(line) || /\s@\s/.test(line)) problems.push({ line: at, reason: "only packages from the index are accepted" });
    else if (!/^[A-Za-z0-9][A-Za-z0-9._-]*(?:\[[^\]]*\])?\s*==\s*[^\s;]+/.test(line)) problems.push({ line: at, reason: "pin each package with ==" });
    else if (!/--hash[= ]sha256:[0-9a-f]{64}/.test(line)) problems.push({ line: at, reason: "add --hash=sha256:… to each package" });
  }
  return problems;
}

export function checkRuntimes(app, prefix, check, isSafeRelativePath) {
  const value = app.runtimes;
  const path = `${prefix}runtimes`;
  if (value === undefined) return;
  if (!isObject(value)) return check.error(path, "type", `${path} must map runtimes to { version, requirements? }`);
  for (const [name, spec] of Object.entries(value)) {
    const at = `${path}.${name}`;
    if (!RUNTIMES.includes(name)) {
      check.error(at, "runtime", `${at}: the only runtime is ${RUNTIMES.join(", ")}`);
      continue;
    }
    if (!isObject(spec)) {
      check.error(at, "type", `${at} must be { version, requirements? }`);
      continue;
    }
    if (typeof spec.version !== "string" || !PYTHON_VERSION.test(spec.version.trim())) check.error(`${at}.version`, "runtime", `${at}.version must be a Python 3 version such as ">=3.11" or "3.12"`);
    if (spec.requirements !== undefined && !isSafeRelativePath(spec.requirements)) {
      check.error(`${at}.requirements`, "runtime-requirements", `${at}.requirements must be a relative path inside the package, with "/" and no ".."`);
    }
    check.unknown(spec, ["version", "requirements"], `${at}.`);
  }
}
