import fs from "node:fs";
import { dirname, isAbsolute, join, posix, win32 } from "node:path";
import { fileURLToPath } from "node:url";
import { plainPath } from "./access.mjs";

const MAX_SYMLINK_HOPS = 16;
const SHORT_NAME_SEGMENT = /^[^/\\]*~\d+(?:\.[^/\\]*)?$/;
const DEVICE_PREFIX = /^(?:\\\\\.\\|\\\?\?\\|\/\/\.\/)/;

export const rawFsOps = {
  lstatSync: fs.lstatSync.bind(fs),
  readlinkSync: fs.readlinkSync.bind(fs),
  realpathNative: (fs.realpathSync.native ?? fs.realpathSync).bind(fs),
};

let bypassDepth = 0;

export function withUnrestrictedFs(fn) {
  bypassDepth += 1;
  try {
    return fn();
  } finally {
    bypassDepth -= 1;
  }
}

export function isFsGuardBypassed() {
  return bypassDepth > 0;
}

export function accessDeniedError(resource, permission = "FileSystemWrite", reason = "Access to this API has been restricted") {
  const err = new Error(reason);
  err.code = "ERR_ACCESS_DENIED";
  err.permission = permission;
  if (resource !== undefined) err.resource = String(resource);
  return err;
}

export function extractRawPath(input, permission) {
  if (typeof input === "string") return input;
  if (Buffer.isBuffer(input) || input instanceof Uint8Array) return Buffer.from(input).toString("utf8");
  if (input instanceof URL) {
    if (input.protocol !== "file:") throw accessDeniedError(input.href, permission, "only file: URLs are permitted");
    try {
      return fileURLToPath(input);
    } catch {
      throw accessDeniedError(input.href, permission, "file: URL could not be resolved");
    }
  }
  throw accessDeniedError(input, permission, "path cannot be determined");
}

function hasAdsColon(text, platform) {
  if (platform !== "win32") return false;
  const withoutDrive = /^[A-Za-z]:/.test(text) ? text.slice(2) : text;
  return withoutDrive.includes(":");
}

export function normalizeForCompare(target, caseInsensitive) {
  const slashed = plainPath(target).replace(/\\/g, "/");
  const trimmed = slashed.length > 1 && !/^[A-Za-z]:\/$/.test(slashed) ? slashed.replace(/\/+$/, "") : slashed;
  return caseInsensitive ? trimmed.toLowerCase() : trimmed;
}

export function isInsideCanonicalRoot(canonicalTarget, canonicalRoot, { caseInsensitive = process.platform === "win32" || process.platform === "darwin" } = {}) {
  if (typeof canonicalTarget !== "string" || typeof canonicalRoot !== "string" || !canonicalTarget || !canonicalRoot) return false;
  const target = normalizeForCompare(canonicalTarget, caseInsensitive);
  const root = normalizeForCompare(canonicalRoot, caseInsensitive);
  if (!target || !root) return false;
  if (target === root) return true;
  const prefix = root.endsWith("/") ? root : `${root}/`;
  return target.startsWith(prefix);
}

function pathFor(platform) {
  return platform === "win32" ? win32 : posix;
}

function splitRawAbsolute(absPath, platform) {
  const p = pathFor(platform);
  const normalizedSep = platform === "win32" ? absPath.replace(/\//g, "\\") : absPath.replace(/\\/g, "/");
  const parsed = p.parse(normalizedSep);
  if (!parsed.root) return null;
  const rest = normalizedSep.slice(parsed.root.length);
  const parts = rest.split(platform === "win32" ? "\\" : "/").filter((part) => part !== "" && part !== ".");
  return { root: parsed.root, parts, sepChar: platform === "win32" ? "\\" : "/" };
}

function validateNewSegment(segment, { platform, rejectShortNames, permission, resource }) {
  if (!segment || segment === "." || segment === ".." || segment.includes("\0") || segment.includes("/") || segment.includes("\\")) {
    throw accessDeniedError(resource, permission, "invalid path segment");
  }
  if ((platform === "win32" || rejectShortNames) && (/[. ]$/.test(segment) || SHORT_NAME_SEGMENT.test(segment))) {
    throw accessDeniedError(resource, permission, "ambiguous Windows short or trailing-dot segment");
  }
}

export function toAbsoluteCandidate(rawInput, { cwd, platform = process.platform, permission = "FileSystemRead" } = {}) {
  const text = extractRawPath(rawInput, permission);
  if (!text || text.includes("\0") || DEVICE_PREFIX.test(text)) {
    throw accessDeniedError(text, permission, "forbidden or malformed path");
  }
  const stripped = plainPath(text);
  if (!stripped || DEVICE_PREFIX.test(stripped) || hasAdsColon(stripped, platform)) {
    throw accessDeniedError(text, permission, "forbidden device or stream path");
  }
  let baseCwd = cwd;
  if (baseCwd === undefined) {
    try {
      baseCwd = process.cwd();
    } catch {
      throw accessDeniedError(text, permission, "working directory cannot be determined");
    }
  }
  const winAbs = platform === "win32" && (/^[A-Za-z]:[\\/]/.test(stripped) || stripped.startsWith("\\\\"));
  const posixAbs = platform !== "win32" && isAbsolute(stripped);
  if (winAbs || posixAbs) return { text, candidate: stripped };
  if (typeof baseCwd !== "string" || !baseCwd) throw accessDeniedError(text, permission, "relative path without working directory");
  const sepChar = platform === "win32" ? "\\" : "/";
  return { text, candidate: `${baseCwd.replace(/[\\/]+$/, "")}${sepChar}${stripped}` };
}

export function resolveBoundedPath(rawInput, options = {}) {
  const platform = options.platform ?? process.platform;
  const permission = options.permission ?? "FileSystemWrite";
  const rejectShortNames = options.rejectShortNames ?? platform === "win32";
  const ops = options.fsOps ?? rawFsOps;
  const { text, candidate } = toAbsoluteCandidate(rawInput, { cwd: options.cwd, platform, permission });

  function resolveStep(currentPath, hops) {
    const p = pathFor(platform);
    const cleanedCurrent = plainPath(currentPath);
    if (hops > MAX_SYMLINK_HOPS) throw accessDeniedError(text, permission, "too many symbolic link levels");
    try {
      return plainPath(ops.realpathNative(cleanedCurrent));
    } catch (err) {
      if (err?.code === "ELOOP") throw accessDeniedError(text, permission, "symbolic link loop");
    }
    const split = splitRawAbsolute(cleanedCurrent, platform);
    if (!split) throw accessDeniedError(text, permission, "non-absolute path");
    const dotDotAt = split.parts.indexOf("..");
    if (dotDotAt >= 0) {
      if (dotDotAt === 0) {
        return resolveStep(`${split.root}${split.parts.slice(1).join(split.sepChar)}`, hops);
      }
      const prefixBeforeDotDot = `${split.root}${split.parts.slice(0, dotDotAt).join(split.sepChar)}`;
      let canonPrefix;
      try {
        canonPrefix = plainPath(ops.realpathNative(prefixBeforeDotDot));
      } catch {
        let st;
        try {
          st = ops.lstatSync(prefixBeforeDotDot);
        } catch {
          throw accessDeniedError(text, permission, "parent before '..' cannot be verified");
        }
        if (!st.isSymbolicLink()) throw accessDeniedError(text, permission, "parent before '..' cannot be canonicalized");
        const linkTarget = plainPath(ops.readlinkSync(prefixBeforeDotDot));
        const joinedLink = p.isAbsolute(linkTarget) ? linkTarget : p.resolve(p.dirname(prefixBeforeDotDot), linkTarget);
        canonPrefix = resolveStep(joinedLink, hops + 1);
      }
      const parentOfCanon = p.dirname(canonPrefix);
      const rest = split.parts.slice(dotDotAt + 1);
      const rebuilt = rest.length > 0 ? `${parentOfCanon.replace(/[\\/]+$/, "")}${split.sepChar}${rest.join(split.sepChar)}` : parentOfCanon;
      return resolveStep(rebuilt, hops + 1);
    }

    const tail = [];
    let cursor = `${split.root}${split.parts.join(split.sepChar)}`;
    while (true) {
      let st = null;
      try {
        st = ops.lstatSync(cursor);
      } catch (err) {
        if (err?.code !== "ENOENT") throw accessDeniedError(text, permission, `path status failed (${err?.code ?? "error"})`);
      }
      if (st) {
        if (st.isSymbolicLink()) {
          let linkTarget;
          try {
            linkTarget = plainPath(ops.readlinkSync(cursor));
          } catch {
            throw accessDeniedError(text, permission, "symbolic link target unreadable");
          }
          const resolvedLink = p.isAbsolute(linkTarget) ? linkTarget : p.resolve(p.dirname(cursor), linkTarget);
          const canonBase = resolveStep(resolvedLink, hops + 1);
          for (const seg of tail) validateNewSegment(seg, { platform, rejectShortNames, permission, resource: text });
          return tail.length > 0 ? [canonBase.replace(/[\\/]+$/, ""), ...tail].join(split.sepChar) : canonBase;
        }
        let canonExisting;
        try {
          canonExisting = plainPath(ops.realpathNative(cursor));
        } catch {
          throw accessDeniedError(text, permission, "existing ancestor could not be canonicalized");
        }
        for (const seg of tail) validateNewSegment(seg, { platform, rejectShortNames, permission, resource: text });
        return tail.length > 0 ? [canonExisting.replace(/[\\/]+$/, ""), ...tail].join(split.sepChar) : canonExisting;
      }
      const parsedCursor = p.parse(cursor);
      if (!parsedCursor.base || cursor === parsedCursor.root) {
        throw accessDeniedError(text, permission, "filesystem root missing");
      }
      tail.unshift(parsedCursor.base);
      cursor = parsedCursor.dir || parsedCursor.root;
    }
  }

  return withUnrestrictedFs(() => resolveStep(candidate, 0));
}

export function createPluginFsPolicy({ dir, dataRoot, hostRoots = [], pinnedPlugin = null, platform = process.platform, caseInsensitive = platform === "win32" || platform === "darwin", rejectShortNames = platform === "win32", fsOps } = {}) {
  const ops = fsOps ?? rawFsOps;
  const canonOrNull = (p) => {
    if (typeof p !== "string" || !p) return null;
    try {
      return withUnrestrictedFs(() => plainPath(ops.realpathNative(p)));
    } catch {
      return null;
    }
  };
  const canonHostRoots = [...new Set(hostRoots.map(canonOrNull).filter(Boolean))];
  const baseDataRoot = dataRoot ?? (dir ? join(dir, "data") : null);
  const basePkgRoot = dir ? join(dir, "packages") : null;
  const rawConfigPath = dir ? plainPath(join(dir, "plugins.yml")) : null;
  const canonConfig = rawConfigPath ? canonOrNull(rawConfigPath) : null;
  const ancestorPackageJsons = new Set();
  for (const start of [dir ? plainPath(dir) : null, canonOrNull(dir)].filter(Boolean)) {
    let cur = start;
    while (cur) {
      ancestorPackageJsons.add(normalizeForCompare(join(cur, "package.json"), caseInsensitive));
      const parent = dirname(cur);
      if (parent === cur) break;
      cur = parent;
    }
  }

  function verifiedPluginSubdir(baseRoot, plugin) {
    if (typeof plugin !== "string" || !plugin || !baseRoot) return null;
    const parts = plugin.split("/");
    if (parts.some((p) => !p || p === "." || p === "..")) return null;
    const target = join(baseRoot, ...parts);
    let st = null;
    try {
      st = withUnrestrictedFs(() => ops.lstatSync(target));
    } catch (err) {
      if (err?.code !== "ENOENT") return null;
    }
    if (st && st.isSymbolicLink()) return null;
    const canonBase = canonOrNull(baseRoot);
    let canonTarget = st ? canonOrNull(target) : null;
    if (!canonTarget && !st && canonBase) {
      try {
        canonTarget = resolveBoundedPath(target, { cwd: canonBase, platform, rejectShortNames, permission: "FileSystemWrite", fsOps: ops });
      } catch {
        return null;
      }
    }
    if (!canonTarget) return null;
    if (canonBase) {
      if (!isInsideCanonicalRoot(canonTarget, canonBase, { caseInsensitive }) || normalizeForCompare(canonTarget, caseInsensitive) === normalizeForCompare(canonBase, caseInsensitive)) {
        return null;
      }
      return canonTarget;
    }
    const tail = `/${parts.join("/")}`;
    const normTarget = normalizeForCompare(canonTarget, caseInsensitive);
    const normTail = caseInsensitive ? tail.toLowerCase() : tail;
    return normTarget.endsWith(normTail) ? canonTarget : null;
  }

  const pluginWriteRoot = (plugin) => verifiedPluginSubdir(baseDataRoot, plugin);

  function pluginReadRoots(plugin) {
    const roots = [...canonHostRoots];
    const writeRoot = pluginWriteRoot(plugin);
    if (writeRoot) roots.push(writeRoot);
    const pkgRoot = verifiedPluginSubdir(basePkgRoot, plugin);
    if (pkgRoot) roots.push(pkgRoot);
    return roots;
  }

  function isPermittedAncestorPackageJson(rawTarget, cwd) {
    const { candidate } = toAbsoluteCandidate(rawTarget, { cwd, platform, permission: "FileSystemRead" });
    const split = splitRawAbsolute(candidate, platform);
    if (!split || split.parts.includes("..")) return null;
    const norm = normalizeForCompare(candidate, caseInsensitive);
    if (!ancestorPackageJsons.has(norm)) return null;
    try {
      const st = withUnrestrictedFs(() => ops.lstatSync(candidate));
      if (st.isSymbolicLink()) return null;
      return withUnrestrictedFs(() => plainPath(ops.realpathNative(candidate)));
    } catch (err) {
      return err?.code === "ENOENT" ? candidate : null;
    }
  }

  function checkWrite(plugin, rawTarget, cwd) {
    const active = plugin ?? pinnedPlugin;
    if (!active || active === "host") throw accessDeniedError(rawTarget, "FileSystemWrite", "cannot determine plugin identity for write");
    const root = pluginWriteRoot(active);
    if (!root) throw accessDeniedError(rawTarget, "FileSystemWrite", `writable data directory for ${active} cannot be verified`);
    const resolved = resolveBoundedPath(rawTarget, { cwd, platform, rejectShortNames, permission: "FileSystemWrite", fsOps: ops });
    if (!isInsideCanonicalRoot(resolved, root, { caseInsensitive })) {
      throw accessDeniedError(rawTarget, "FileSystemWrite", `plugin ${active} cannot write outside its own data directory`);
    }
    return resolved;
  }

  function checkRead(plugin, rawTarget, cwd, explicitPlugin = Boolean(plugin)) {
    const active = plugin ?? pinnedPlugin;
    if (!active || active === "host") throw accessDeniedError(rawTarget, "FileSystemRead", "cannot determine plugin identity for read");
    const pkgJson = isPermittedAncestorPackageJson(rawTarget, cwd);
    if (pkgJson) return pkgJson;
    if (!explicitPlugin && rawConfigPath) {
      const { candidate } = toAbsoluteCandidate(rawTarget, { cwd, platform, permission: "FileSystemRead" });
      const normCandidate = normalizeForCompare(candidate, caseInsensitive);
      if (normCandidate === normalizeForCompare(rawConfigPath, caseInsensitive) || (canonConfig && normCandidate === normalizeForCompare(canonConfig, caseInsensitive))) {
        return canonConfig ?? candidate;
      }
    }
    const resolved = resolveBoundedPath(rawTarget, { cwd, platform, rejectShortNames, permission: "FileSystemRead", fsOps: ops });
    const norm = normalizeForCompare(resolved, caseInsensitive);
    if (ancestorPackageJsons.has(norm)) return resolved;
    if (canonConfig && !explicitPlugin && norm === normalizeForCompare(canonConfig, caseInsensitive)) return resolved;
    const roots = pluginReadRoots(active);
    if (roots.length === 0 || !roots.some((root) => isInsideCanonicalRoot(resolved, root, { caseInsensitive }))) {
      throw accessDeniedError(rawTarget, "FileSystemRead", `plugin ${active} cannot read outside its permitted directories`);
    }
    return resolved;
  }

  return { checkWrite, checkRead, pluginWriteRoot, pluginReadRoots };
}
