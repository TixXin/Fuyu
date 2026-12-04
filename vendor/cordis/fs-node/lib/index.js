var __defProp = Object.defineProperty;
var __name = (target, value) => __defProp(target, "name", { value, configurable: true });

// src/index.ts
import {
  BaseFs,
  FsError as FsError2
} from "@cordisjs/fs";
import {
  access,
  constants,
  copyFile,
  lstat,
  mkdir,
  open,
  opendir,
  readlink,
  realpath,
  rename,
  rm,
  rmdir,
  stat,
  symlink,
  unlink
} from "node:fs/promises";
import { basename, dirname as dirname2, isAbsolute, parse, resolve as resolve2, sep as sep2 } from "node:path";
import { fileURLToPath, pathToFileURL as pathToFileURL2 } from "node:url";

// src/error.ts
import { FsError } from "@cordisjs/fs";
var changes = ["write", "rename", "remove", "copy"];
function getCode(code, operation) {
  switch (code) {
    case "ENOENT":
      return "NotFound";
    // POSIX allows `rmdir()` and `rename()` to report a non-empty directory with `EEXIST`
    case "EEXIST":
      return operation === "remove" || operation === "rename" ? "DirectoryNotEmpty" : "AlreadyExists";
    case "ENOTDIR":
      return "NotADirectory";
    case "EISDIR":
      return "IsADirectory";
    // `readlink()` reports an entry that is not a symbolic link with `EINVAL`
    case "EINVAL":
      return operation === "readlink" ? "NotALink" : "Unknown";
    case "ENOTEMPTY":
      return "DirectoryNotEmpty";
    case "EPERM":
      if (process.platform === "win32" && changes.includes(operation)) return "Busy";
      return "PermissionDenied";
    case "EACCES":
    case "EROFS":
      return "PermissionDenied";
    case "EBUSY":
      return "Busy";
    case "EXDEV":
      return "CrossesDevices";
    case "ENOTSUP":
    case "EOPNOTSUPP":
      return "NotSupported";
    case "ENAMETOOLONG":
    case "ELOOP":
      return "InvalidPath";
    default:
      return "Unknown";
  }
}
__name(getCode, "getCode");
function toFsError(error, url, operation) {
  if (error instanceof FsError) return error;
  const code = error?.code;
  if (typeof code !== "string" || !/^E[A-Z0-9]+$/.test(code)) return error;
  return new FsError(getCode(code, operation), url, error.message, { cause: error });
}
__name(toFsError, "toFsError");

// src/watcher.ts
import { createFilter } from "@cordisjs/fs";
import { watch } from "chokidar";
import { statSync } from "node:fs";
import { dirname, relative, resolve, sep } from "node:path";
import { pathToFileURL } from "node:url";
function watchPath(watcher, filename) {
  const keep = watcher.options.filter && createFilter(watcher.options.filter);
  const isFile = !statSync(filename, { throwIfNoEntry: false })?.isDirectory();
  const root = isFile ? dirname(filename) : filename;
  const instance = watch(root, {
    ignoreInitial: true,
    depth: isFile ? 0 : void 0,
    // chokidar also tests the root itself
    ignored: /* @__PURE__ */ __name((path, stats) => {
      path = resolve(path);
      if (path === root) return false;
      if (stats && !stats.isFile() && !stats.isDirectory() && !stats.isSymbolicLink()) return true;
      if (isFile) return path !== filename;
      if (!keep) return false;
      if (!stats || stats.isSymbolicLink()) return false;
      return !keep(relative(root, path).split(sep).join("/"), stats.isDirectory());
    }, "ignored")
  });
  instance.on("error", (error) => watcher.emit("error", error));
  instance.on("change", (path) => watcher.emit("change", pathToFileURL(resolve(path))));
  instance.once("ready", () => watcher.emit("ready"));
  return () => instance.close();
}
__name(watchPath, "watchPath");

// src/index.ts
var driveRelative = /^[a-zA-Z]:(?![\\/])/;
function invalidPath(url, message, cause) {
  return new FsError2("InvalidPath", url, message, { cause });
}
__name(invalidPath, "invalidPath");
function toPath(url) {
  let filename;
  try {
    filename = fileURLToPath(url);
  } catch (error) {
    throw invalidPath(url, `invalid file URL ${JSON.stringify(url.href)}`, error);
  }
  if (process.platform === "win32" && driveRelative.test(filename)) {
    throw invalidPath(url, `expected an absolute path, got the drive-relative form ${JSON.stringify(filename)} from ${JSON.stringify(url.href)}`);
  }
  return filename;
}
__name(toPath, "toPath");
var trailingSeparators = process.platform === "win32" ? /[\\/]+$/ : /\/+$/;
function toEntry(filename) {
  const stripped = filename.replace(trailingSeparators, "");
  return filename.slice(0, Math.max(parse(filename).root.length, stripped.length));
}
__name(toEntry, "toEntry");
async function assertDirectory(entry, info, url) {
  const target = info.isSymbolicLink() ? await stat(entry) : info;
  if (!target.isDirectory()) {
    throw new FsError2("NotADirectory", url, `expected a directory at ${url.href}`);
  }
}
__name(assertDirectory, "assertDirectory");
function assertFile(filename, url) {
  if (!trailingSeparators.test(filename)) return;
  throw new FsError2("IsADirectory", url, `expected a file at ${url.href}`);
}
__name(assertFile, "assertFile");
async function run(url, operation, callback) {
  const filename = toPath(url);
  return call(url, operation, () => callback(filename));
}
__name(run, "run");
async function call(url, operation, callback) {
  try {
    return await callback();
  } catch (error) {
    throw toFsError(error, url, operation);
  }
}
__name(call, "call");
function getType(info) {
  if (info.isFile()) return "file";
  if (info.isDirectory()) return "directory";
  if (info.isSymbolicLink()) return "symlink";
  return "other";
}
__name(getType, "getType");
function toVersion(info) {
  return `${info.dev}-${info.ino}-${info.mtimeNs}-${info.ctimeNs}-${info.size}`;
}
__name(toVersion, "toVersion");
function toStats(info) {
  const stats = {
    type: getType(info),
    size: Number(info.size),
    mtime: info.mtime,
    mode: Number(info.mode & 0o7777n),
    ino: info.ino,
    dev: info.dev
  };
  if (stats.type === "file") stats.version = toVersion(info);
  return stats;
}
__name(toStats, "toStats");
function mismatch(url, ifMatch, found, cause) {
  return new FsError2("VersionMismatch", url, `expected a file of version ${JSON.stringify(ifMatch)} at ${url.href}, found ${found}`, { cause });
}
__name(mismatch, "mismatch");
function matchFile(url, info, ifMatch) {
  if (!info.isFile()) throw mismatch(url, ifMatch, info.isDirectory() ? "a directory" : "an entry of another type");
  const version = toVersion(info);
  if (version !== ifMatch) throw mismatch(url, ifMatch, `version ${JSON.stringify(version)}`);
}
__name(matchFile, "matchFile");
var nonblock = process.platform === "win32" ? 0 : constants.O_NONBLOCK;
async function openMatching(filename, url, ifMatch) {
  let handle;
  try {
    handle = await open(filename, constants.O_WRONLY | nonblock);
  } catch (error) {
    const code = error.code;
    if (code === "ENOENT") throw mismatch(url, ifMatch, "no entry", error);
    if (code === "ENXIO") throw mismatch(url, ifMatch, "an entry of another type", error);
    if (code === "EISDIR") throw mismatch(url, ifMatch, "a directory", error);
    throw toFsError(error, url, "write");
  }
  try {
    matchFile(url, await handle.stat({ bigint: true }), ifMatch);
    return handle;
  } catch (error) {
    await handle.close().catch(() => {
    });
    throw toFsError(error, url, "write");
  }
}
__name(openMatching, "openMatching");
var CHUNK_SIZE = 64 * 1024;
function linkTarget(filename, target) {
  if (process.platform === "win32") return resolve2(dirname2(filename), target);
  if (isAbsolute(target)) return target;
  const directory = dirname2(filename);
  return directory.endsWith(sep2) ? directory + target : directory + sep2 + target;
}
__name(linkTarget, "linkTarget");
function decodePath(bytes, url) {
  try {
    return new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(bytes);
  } catch (cause) {
    throw new FsError2("InvalidPath", url, `cannot represent a path below ${url.href}, which is not valid UTF-8`, { cause });
  }
}
__name(decodePath, "decodePath");
var MAX_LINKS = 40;
var NodeFs = class extends BaseFs {
  static {
    __name(this, "NodeFs");
  }
  capabilities = {
    range: "unsigned",
    exclusive: true,
    conditional: { stat: true, read: true, write: true }
  };
  constructor(ctx, config = {}) {
    super(ctx, { mount: config.mount ?? "file:" });
  }
  // The version is checked on the handle that the stream reads.
  async read(url, { start = 0, end = Infinity, ifMatch } = {}) {
    const filename = toPath(url);
    assertFile(filename, url);
    const opening = call(url, "read", () => open(filename, ifMatch === void 0 ? "r" : constants.O_RDONLY | nonblock));
    let closing;
    const close = /* @__PURE__ */ __name(() => closing ??= opening.then(
      (handle) => call(url, "read", () => handle.close()),
      () => {
      }
    ), "close");
    let checked;
    if (ifMatch !== void 0) {
      try {
        const handle = await opening.catch((error) => {
          throw error instanceof FsError2 && error.code === "IsADirectory" ? mismatch(url, ifMatch, "a directory", error) : error;
        });
        checked = await call(url, "read", () => handle.stat({ bigint: true }));
        matchFile(url, checked, ifMatch);
      } catch (error) {
        await close().catch(() => {
        });
        throw error;
      }
    }
    let offset = 0;
    let positioned = false;
    const stream = new ReadableStream({
      async start(controller) {
        const handle = await opening;
        if (start === 0 && end > 0) return;
        try {
          const info = checked ?? await call(url, "read", () => handle.stat());
          if (info.isDirectory()) throw new FsError2("IsADirectory", url, `is a directory: ${url.href}`);
          if (end <= start) {
            await close();
            controller.close();
          } else if (info.isFile()) {
            positioned = true;
            offset = start;
          }
        } catch (error) {
          await close().catch(() => {
          });
          throw error;
        }
      },
      async pull(controller) {
        try {
          const handle = await opening;
          while (offset < end) {
            const buffer = new Uint8Array(Math.min(CHUNK_SIZE, end - offset));
            const { bytesRead } = await call(url, "read", () => handle.read(buffer, 0, buffer.length, positioned ? offset : null));
            if (!bytesRead) break;
            const from = Math.max(0, start - offset);
            offset += bytesRead;
            if (from < bytesRead) {
              controller.enqueue(buffer.subarray(from, bytesRead));
              if (offset < end) return;
            }
          }
          await close();
          controller.close();
        } catch (error) {
          await close().catch(() => {
          });
          throw error;
        }
      },
      cancel: close
    }, { highWaterMark: 0 });
    return { stream };
  }
  // A conditional write opens the existing file without truncating it,
  // checks its version on the handle, and truncates it then.
  async write(url, body, { mode, exclusive, ifMatch }) {
    const filename = toPath(url);
    assertFile(filename, url);
    const handle = ifMatch === void 0 ? await call(url, "write", () => open(filename, exclusive ? "wx" : "w", mode)) : await openMatching(filename, url, ifMatch);
    try {
      if (mode !== void 0) await call(url, "write", () => handle.chmod(mode));
      if (ifMatch !== void 0) await call(url, "write", () => handle.truncate(0));
      for await (const chunk of body.values({ preventCancel: true })) {
        for (let offset = 0; offset < chunk.byteLength; ) {
          const { bytesWritten } = await call(url, "write", () => handle.write(chunk, offset));
          offset += bytesWritten;
        }
      }
      await call(url, "write", () => handle.close());
    } catch (error) {
      body.cancel(error).catch(() => {
      });
      const created = exclusive ? await handle.stat({ bigint: true }).catch(() => void 0) : void 0;
      await handle.close().catch(() => {
      });
      if (created) {
        const entry = await lstat(filename, { bigint: true }).catch(() => void 0);
        if (entry?.dev === created.dev && entry.ino === created.ino) await unlink(filename).catch(() => {
        });
      }
      throw error;
    }
    return {};
  }
  async access(url, mode) {
    return run(url, "access", async (filename) => {
      const entry = toEntry(filename);
      if (entry !== filename) await assertDirectory(entry, await stat(entry), url);
      if (mode === "write") await access(filename, constants.W_OK);
    });
  }
  async rename(src, dest) {
    const to = toPath(dest);
    return run(src, "rename", async (from) => {
      const source = toEntry(from);
      const target = toEntry(to);
      if (source !== from || target !== to) {
        await assertDirectory(source, await stat(source), src);
      }
      await rename(source, target);
    });
  }
  async remove(url, options) {
    return run(url, "remove", async (filename) => {
      const entry = toEntry(filename);
      const info = await lstat(entry);
      if (entry !== filename) await assertDirectory(entry, info, url);
      if (!info.isDirectory()) {
        await unlink(entry);
      } else if (options.recursive) {
        await rm(entry, { recursive: true });
      } else {
        await rmdir(entry);
      }
    });
  }
  async stat(url, options) {
    return run(url, "stat", async (filename) => {
      const entry = toEntry(filename);
      if (entry !== filename) {
        const info = await stat(entry, { bigint: true });
        await assertDirectory(entry, info, url);
        return toStats(info);
      }
      return toStats(options.follow ? await stat(entry, { bigint: true }) : await lstat(entry, { bigint: true }));
    });
  }
  async *readdir(url) {
    const filename = toPath(url);
    const dir = await call(url, "readdir", () => opendir(filename));
    try {
      while (true) {
        const dirent = await call(url, "readdir", () => dir.read());
        if (!dirent) return;
        yield { name: dirent.name, type: getType(dirent) };
      }
    } finally {
      await dir.close().catch(() => {
      });
    }
  }
  async mkdir(url, options) {
    return run(url, "mkdir", async (filename) => {
      await mkdir(filename, { recursive: options.recursive });
    });
  }
  // `copyFile()` clones the file where the file system supports it, and gives
  // the destination the permission bits of the source.
  async copy(src, dest, options) {
    const from = toPath(src);
    const to = toPath(dest);
    assertFile(from, src);
    assertFile(to, dest);
    const flags = constants.COPYFILE_FICLONE | (options.exclusive ? constants.COPYFILE_EXCL : 0);
    try {
      await copyFile(from, to, flags);
    } catch (error) {
      const code = error.code;
      if (process.platform === "win32" && code === "EPERM" && (await stat(to).catch(() => void 0))?.isDirectory()) {
        throw new FsError2("IsADirectory", dest, `is a directory: ${dest.href}`, { cause: error });
      }
      throw toFsError(error, code === "EEXIST" ? dest : src, "copy");
    }
  }
  async symlink(target, url) {
    return run(url, "symlink", async (filename) => {
      const entry = toEntry(filename);
      if (entry !== filename) {
        await lstat(entry);
        throw new FsError2("AlreadyExists", url, `an entry exists at ${url.href}`);
      }
      try {
        await symlink(target, entry);
      } catch (error) {
        if (process.platform !== "win32" || error.code !== "EPERM") throw error;
        const info = await stat(resolve2(dirname2(entry), target)).catch(() => void 0);
        if (info?.isDirectory()) return symlink(target, entry, "junction");
        if (await lstat(entry).catch(() => void 0)) {
          throw new FsError2("AlreadyExists", url, `an entry exists at ${url.href}`, { cause: error });
        }
        throw error;
      }
    });
  }
  async readlink(url) {
    const target = await run(url, "readlink", async (filename) => {
      const entry = toEntry(filename);
      if (entry !== filename) {
        await assertDirectory(entry, await stat(entry), url);
        throw new FsError2("NotALink", url, `expected a symbolic link at ${url.href}`);
      }
      return decodePath(await readlink(entry, { encoding: "buffer" }), url);
    });
    return { target };
  }
  // The system resolves an existing entry, with its limit of links and the
  // directory that a trailing separator requires. A missing entry, or the
  // target of a dangling link, is located by following the links of the last
  // component here: the file system resolves the other components, and
  // `realpath()` of `node:fs` the directory of the missing entry.
  async realpath(url) {
    const resolved = await run(url, "realpath", async (filename) => {
      try {
        const info = await stat(filename);
        if (trailingSeparators.test(filename) && !info.isDirectory()) {
          throw new FsError2("NotADirectory", url, `expected a directory at ${url.href}`);
        }
        return pathToFileURL2(decodePath(await realpath(filename, { encoding: "buffer" }), url));
      } catch (error) {
        if (error.code !== "ENOENT") throw error;
      }
      let entry = toEntry(filename);
      let directory = trailingSeparators.test(filename);
      for (let links = 0; ; links++) {
        const info = await lstat(entry).catch((error) => {
          if (error.code !== "ENOENT") throw error;
        });
        if (info?.isSymbolicLink()) {
          if (links === MAX_LINKS) throw new FsError2("InvalidPath", url, `too many symbolic links at ${url.href}`);
          const target = decodePath(await readlink(entry, { encoding: "buffer" }), url);
          if (trailingSeparators.test(target)) directory = true;
          entry = toEntry(linkTarget(entry, target));
          continue;
        }
        if (info) {
          if (directory && !info.isDirectory()) throw new FsError2("NotADirectory", url, `expected a directory at ${url.href}`);
          return pathToFileURL2(decodePath(await realpath(entry, { encoding: "buffer" }), url));
        }
        const parent = decodePath(await realpath(dirname2(entry), { encoding: "buffer" }), url);
        const name = basename(entry) + (directory ? sep2 : "");
        return pathToFileURL2(parent.endsWith(sep2) ? parent + name : parent + sep2 + name);
      }
    });
    return { url: resolved };
  }
  watch(watcher) {
    return watchPath(watcher, resolve2(toPath(watcher.url)));
  }
};
var index_default = NodeFs;
export {
  index_default as default
};
