import fs from "node:fs";
import fsp from "node:fs/promises";
import { syncBuiltinESMExports } from "node:module";
import { dirname, isAbsolute, resolve } from "node:path";
import { currentPlugin } from "./access.mjs";
import {
  accessDeniedError,
  createPluginFsPolicy,
  extractRawPath,
  isFsGuardBypassed,
  isInsideCanonicalRoot,
  resolveBoundedPath,
  withUnrestrictedFs,
} from "./fs-path.mjs";

export { accessDeniedError, createPluginFsPolicy, isInsideCanonicalRoot, resolveBoundedPath, withUnrestrictedFs };

const WRITE_FLAG_CHARS = /[wa+]/;

function isWriteOpenFlag(flags) {
  if (flags === undefined || flags === null) return false;
  if (typeof flags === "string") return WRITE_FLAG_CHARS.test(flags);
  if (typeof flags === "number") {
    const { O_WRONLY = 1, O_RDWR = 2, O_CREAT = 64, O_TRUNC = 512, O_APPEND = 1024 } = fs.constants ?? {};
    return (flags & (O_WRONLY | O_RDWR | O_CREAT | O_TRUNC | O_APPEND)) !== 0;
  }
  return true;
}

export function installRestrictedFsGuard(options) {
  const policy = createPluginFsPolicy(options);
  const isKnownPlugin = typeof options?.isPlugin === "function" ? options.isPlugin : (id) => Boolean(id && id !== "host");
  const resolveExplicit = () => {
    const cur = currentPlugin();
    return cur && isKnownPlugin(cur) ? cur : null;
  };
  const activeCaller = () => {
    if (isFsGuardBypassed()) return null;
    return resolveExplicit() ?? options?.pinnedPlugin ?? null;
  };
  const guardWrite = (target) => {
    const who = activeCaller();
    if (who) policy.checkWrite(who, target);
  };
  const guardRead = (target) => {
    if (isFsGuardBypassed()) return;
    const explicit = resolveExplicit();
    const who = explicit ?? options?.pinnedPlugin ?? null;
    if (who) policy.checkRead(who, target, undefined, Boolean(explicit));
  };
  const guardLink = (target, linkPath, isSymlink) => {
    const who = activeCaller();
    if (!who) return;
    const dest = policy.checkWrite(who, linkPath);
    const rawTarget = extractRawPath(target, "FileSystemWrite");
    const resolvedTarget = isSymlink && !isAbsolute(rawTarget) ? resolve(dirname(dest), rawTarget) : rawTarget;
    policy.checkWrite(who, resolvedTarget);
  };

  const patchedFs = [];
  const patchedFsp = [];
  const patchSync = (obj, store, name, before) => {
    if (typeof obj[name] !== "function") return;
    const original = obj[name];
    store.push([name, original]);
    obj[name] = function (...args) {
      before(...args);
      return withUnrestrictedFs(() => Reflect.apply(original, this, args));
    };
  };
  const patchCb = (obj, store, name, before) => {
    if (typeof obj[name] !== "function") return;
    const original = obj[name];
    store.push([name, original]);
    obj[name] = function (...args) {
      const cb = typeof args[args.length - 1] === "function" ? args[args.length - 1] : null;
      try {
        before(...args);
      } catch (err) {
        if (cb) return void queueMicrotask(() => cb(err));
        throw err;
      }
      return withUnrestrictedFs(() => Reflect.apply(original, this, args));
    };
  };
  const patchAsync = (obj, store, name, before) => {
    if (typeof obj[name] !== "function") return;
    const original = obj[name];
    store.push([name, original]);
    obj[name] = async function (...args) {
      before(...args);
      return withUnrestrictedFs(() => Reflect.apply(original, this, args));
    };
  };

  for (const name of ["writeFileSync", "appendFileSync", "mkdirSync", "rmdirSync", "rmSync", "unlinkSync", "truncateSync", "chmodSync", "chownSync", "lchmodSync", "lchownSync", "utimesSync", "lutimesSync", "mkdtempSync", "createWriteStream"]) {
    patchSync(fs, patchedFs, name, (p) => guardWrite(p));
  }
  for (const name of ["writeFile", "appendFile", "mkdir", "rmdir", "rm", "unlink", "truncate", "chmod", "chown", "lchmod", "lchown", "utimes", "lutimes", "mkdtemp"]) {
    patchCb(fs, patchedFs, name, (p) => guardWrite(p));
    patchAsync(fsp, patchedFsp, name, (p) => guardWrite(p));
  }
  for (const name of ["readFileSync", "readdirSync", "opendirSync", "statSync", "lstatSync", "realpathSync", "readlinkSync", "accessSync", "createReadStream", "existsSync"]) {
    patchSync(fs, patchedFs, name, (p) => guardRead(p));
  }
  for (const name of ["readFile", "readdir", "opendir", "stat", "lstat", "realpath", "readlink", "access"]) {
    patchCb(fs, patchedFs, name, (p) => guardRead(p));
    patchAsync(fsp, patchedFsp, name, (p) => guardRead(p));
  }
  patchSync(fs, patchedFs, "openSync", (p, flags) => (isWriteOpenFlag(flags) ? guardWrite(p) : guardRead(p)));
  patchCb(fs, patchedFs, "open", (p, flags) => (typeof flags === "function" || !isWriteOpenFlag(flags) ? guardRead(p) : guardWrite(p)));
  patchAsync(fsp, patchedFsp, "open", (p, flags) => (isWriteOpenFlag(flags) ? guardWrite(p) : guardRead(p)));

  patchSync(fs, patchedFs, "renameSync", (from, to) => (guardWrite(from), guardWrite(to)));
  patchCb(fs, patchedFs, "rename", (from, to) => (guardWrite(from), guardWrite(to)));
  patchAsync(fsp, patchedFsp, "rename", (from, to) => (guardWrite(from), guardWrite(to)));

  for (const [syncName, asyncName] of [["copyFileSync", "copyFile"], ["cpSync", "cp"]]) {
    patchSync(fs, patchedFs, syncName, (src, dest) => (guardRead(src), guardWrite(dest)));
    patchCb(fs, patchedFs, asyncName, (src, dest) => (guardRead(src), guardWrite(dest)));
    patchAsync(fsp, patchedFsp, asyncName, (src, dest) => (guardRead(src), guardWrite(dest)));
  }
  patchSync(fs, patchedFs, "symlinkSync", (target, p) => guardLink(target, p, true));
  patchCb(fs, patchedFs, "symlink", (target, p) => guardLink(target, p, true));
  patchAsync(fsp, patchedFsp, "symlink", (target, p) => guardLink(target, p, true));

  patchSync(fs, patchedFs, "linkSync", (existing, next) => guardLink(existing, next, false));
  patchCb(fs, patchedFs, "link", (existing, next) => guardLink(existing, next, false));
  patchAsync(fsp, patchedFsp, "link", (existing, next) => guardLink(existing, next, false));

  syncBuiltinESMExports();

  return () => {
    for (const [name, original] of patchedFs) fs[name] = original;
    for (const [name, original] of patchedFsp) fsp[name] = original;
    syncBuiltinESMExports();
  };
}
