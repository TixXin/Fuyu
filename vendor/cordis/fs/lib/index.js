var __defProp = Object.defineProperty;
var __name = (target, value) => __defProp(target, "name", { value, configurable: true });

// src/index.ts
import { Service } from "cordis";
import { pathToFileURL } from "node:url";

// src/error.ts
var kFsError = /* @__PURE__ */ Symbol.for("cordis.fs.error");
var FsError = class extends Error {
  constructor(code, url, message, options) {
    super(message, options);
    this.code = code;
    this.url = url;
  }
  code;
  url;
  static {
    __name(this, "FsError");
  }
  // `instanceof` also recognizes an error from another copy of this package
  static [Symbol.hasInstance](value) {
    return !!value?.[kFsError];
  }
  name = "FsError";
};
FsError.prototype[kFsError] = true;

// src/path.ts
var scheme = /^[a-zA-Z][a-zA-Z\d+.-]+:/;
var drive = /^[a-zA-Z]:[\\/]/;
function encodeName(name) {
  return name.replace(/[\x00-\x20%?#\\]/g, (char) => {
    return "%" + char.charCodeAt(0).toString(16).toUpperCase().padStart(2, "0");
  });
}
__name(encodeName, "encodeName");
function invalid(path, message, cause) {
  return new FsError("InvalidPath", void 0, `${message}, got ${JSON.stringify(path)}`, { cause });
}
__name(invalid, "invalid");
function toBase(base) {
  const url = new URL(base);
  url.search = "";
  url.hash = "";
  if (!url.pathname.endsWith("/")) url.pathname += "/";
  return url;
}
__name(toBase, "toBase");
function toSegments(names, prefix, base) {
  const segments = [];
  for (const name of names) {
    if (name === "" || name === ".") continue;
    let encoded = encodeName(name);
    if (base.protocol === "file:" && /^[a-zA-Z]\|$/.test(name) && (!segments.length || segments.at(-1) === "..")) {
      const url = new URL(prefix + [...segments, name].join("/"), base);
      if (url.pathname === "/" + name[0] + ":") encoded = name[0] + "%7C";
    }
    segments.push(encoded);
  }
  return segments;
}
__name(toSegments, "toSegments");
function toReference(path, base) {
  let prefix = "./";
  const network = /^[\\/]{2}([^\\/]+)/.exec(path);
  if (network) {
    prefix = "//" + network[1] + "/";
    path = path.slice(network[0].length);
  } else if (drive.test(path)) {
    prefix = base.protocol === "file:" ? "///" : "/";
  } else if (/^[\\/]/.test(path)) {
    prefix = "/";
  }
  const names = path.split(/[\\/]/);
  const segments = toSegments(names, prefix, base);
  const last = names[names.length - 1];
  const directory = segments.length && (last === "" || last === "." || last === "..");
  return prefix + segments.join("/") + (directory ? "/" : "");
}
__name(toReference, "toReference");
function isUrl(path) {
  return scheme.test(path);
}
__name(isUrl, "isUrl");
function resolvePath(path, base) {
  if (path instanceof URL) return path;
  if (typeof path === "string" && isUrl(path)) {
    try {
      return new URL(path);
    } catch (error) {
      throw invalid(path, "expected a valid URL", error);
    }
  }
  if (!base) throw invalid(path, "expected an absolute URL without a base URL");
  if (typeof path !== "string") {
    for (const name of path) {
      if (!name || name === "." || name === ".." || name.includes("/")) {
        throw invalid(path, "expected names of entries");
      }
    }
  }
  try {
    const directory = toBase(base);
    const reference = typeof path === "string" ? toReference(path, directory) : "./" + toSegments(path, "./", directory).join("/");
    return new URL(reference, directory);
  } catch (error) {
    throw invalid(path, "expected a base URL with a hierarchical path", error);
  }
}
__name(resolvePath, "resolvePath");
function assertLocation(url) {
  const { href, protocol, pathname } = url;
  if (!pathname.startsWith("/") && !href.startsWith(protocol + "//")) return;
  if (url.search || url.hash || href.endsWith("?") || href.endsWith("#")) {
    throw new FsError("InvalidPath", url, `expected a location without a query or fragment, got ${href}`);
  }
  for (const segment of pathname.split("/")) {
    if (/%2f/i.test(segment)) {
      throw new FsError("InvalidPath", url, `expected a location without an encoded separator, got ${href}`);
    }
    try {
      decodeURIComponent(segment);
    } catch (error) {
      throw new FsError("InvalidPath", url, `invalid percent-encoding in ${href}`, { cause: error });
    }
  }
}
__name(assertLocation, "assertLocation");
function isHierarchical(url) {
  return URL.canParse(".", url);
}
__name(isHierarchical, "isHierarchical");

// src/slice.ts
function maxLength({ start = 0, end }) {
  if (end === void 0) return start < 0 ? -start : Infinity;
  if (start >= 0) return end < 0 ? Infinity : Math.max(0, end - start);
  return end < 0 ? Math.max(0, end - start) : Math.min(-start, end);
}
__name(maxLength, "maxLength");
function range(start, end) {
  const slice = {};
  if (start) slice.start = start;
  if (end !== void 0) slice.end = end;
  return slice;
}
__name(range, "range");
function merge(first, start, end) {
  const from = first.start ?? 0;
  const to = first.end;
  if (from >= 0 && start >= 0) {
    if ((to ?? 0) >= 0 && (end ?? 0) >= 0) {
      const limit = to ?? Number.MAX_SAFE_INTEGER;
      return range(Math.min(from + start, limit), end === void 0 ? to : Math.min(from + end, limit));
    }
    if ((to ?? 0) <= 0 && (end ?? 0) <= 0) {
      const suffix = (to ?? 0) + (end ?? 0);
      return range(Math.min(from + start, Number.MAX_SAFE_INTEGER), Math.max(suffix, -Number.MAX_SAFE_INTEGER));
    }
  }
  if (from < 0 && start < 0 && to === void 0 && end === void 0) {
    return range(Math.max(from, start));
  }
}
__name(merge, "merge");
function appendSlice(slices, start, end) {
  if (!start && end === void 0) return slices;
  const next = range(start, end);
  const last = slices.at(-1);
  const available = last ? maxLength(last) : Infinity;
  if (!maxLength(next) || !available || start >= available) return [{ end: 0 }];
  const merged = last && merge(last, start, end);
  return merged ? [...slices.slice(0, -1), merged] : [...slices, next];
}
__name(appendSlice, "appendSlice");
function offset(index, size) {
  return index < 0 ? Math.max(0, size + index) : Math.min(index, size);
}
__name(offset, "offset");
function resolveSlices(slices, size) {
  let start = 0;
  let length = size;
  for (const slice of slices) {
    const from = offset(slice.start ?? 0, length);
    const to = offset(slice.end ?? length, length);
    start += from;
    length = Math.max(0, to - from);
  }
  return range(start, start + length);
}
__name(resolveSlices, "resolveSlices");
var ByteQueue = class {
  static {
    __name(this, "ByteQueue");
  }
  first;
  last;
  length = 0;
  // Keeps the last capacity bytes and releases the older bytes in order.
  retainLast(bytes, capacity, output) {
    const excess = Math.max(0, this.length + bytes.length - capacity);
    const prefix = Math.max(0, excess - this.length);
    this.drain(excess, output);
    if (prefix) output?.enqueue(prefix === bytes.length ? bytes : bytes.subarray(0, prefix));
    if (prefix < bytes.length) {
      const chunk = { bytes: new Uint8Array(bytes.subarray(prefix)) };
      if (this.last) this.last.next = chunk;
      else this.first = chunk;
      this.last = chunk;
      this.length += chunk.bytes.length;
    }
    return excess;
  }
  // Removes up to count bytes, emitting them when a controller is supplied.
  drain(count, controller) {
    while (count > 0 && this.first) {
      const { bytes, next } = this.first;
      const length = Math.min(count, bytes.length);
      if (length < bytes.length) {
        controller?.enqueue(bytes.slice(0, length));
        this.first.bytes = bytes.subarray(length);
      } else {
        controller?.enqueue(bytes);
        this.first = next;
      }
      count -= length;
      this.length -= length;
    }
    if (!this.first) this.last = void 0;
  }
};
function sliceStream(source, { start = 0, end }) {
  const reader = source.getReader();
  const tail = new ByteQueue();
  const absoluteEnd = end !== void 0 && end >= 0 ? end : Infinity;
  const limit = absoluteEnd - Math.min(start, 0);
  let size = 0;
  let cancelled = false;
  return new ReadableStream({
    async pull(controller) {
      while (true) {
        const { done, value } = await reader.read();
        if (cancelled) return;
        if (done) {
          if (start < 0) {
            tail.drain(offset(end ?? size, size) - offset(start, size), controller);
          }
          return controller.close();
        }
        const position = size;
        size += value.length;
        const from = Math.max(0, start - position);
        const to = Math.min(size, absoluteEnd);
        const bytes = !from && to === size ? value : value.subarray(from, Math.max(0, to - position));
        const keep = start < 0 ? Math.max(0, to - offset(start, size)) : Math.max(0, -(end ?? 0));
        const output = start >= 0 ? controller : void 0;
        const released = tail.retainLast(bytes, keep, output);
        if (size >= limit) {
          controller.close();
          reader.cancel().catch(() => {
          });
          return;
        }
        if (output && released) return;
      }
    },
    cancel(reason) {
      cancelled = true;
      return reader.cancel(reason);
    }
  }, { highWaterMark: 0 });
}
__name(sliceStream, "sliceStream");

// src/version.ts
function checkVersion(value) {
  if (value !== void 0 && typeof value !== "string") {
    throw new TypeError(`expected \`ifMatch\` as a string, got ${value === null ? "null" : typeof value}`);
  }
}
__name(checkVersion, "checkVersion");
function matchVersion(url, stats, ifMatch, prefix) {
  if (!stats) {
    throw new FsError("VersionMismatch", url, `expected a file of version ${JSON.stringify(ifMatch)} at ${url.href}, found no entry`);
  }
  if (stats.type !== "file") {
    throw new FsError("VersionMismatch", url, `expected a file of version ${JSON.stringify(ifMatch)} at ${url.href}, found a ${stats.type}`);
  }
  if (typeof stats.version !== "string") {
    throw new FsError("Unknown", url, `the provider mounted at ${prefix} reports no version of the file at ${url.href}`);
  }
  if (stats.version !== ifMatch) {
    throw new FsError("VersionMismatch", url, `expected a file of version ${JSON.stringify(ifMatch)} at ${url.href}, found version ${JSON.stringify(stats.version)}`);
  }
}
__name(matchVersion, "matchVersion");

// src/ref.ts
function toSource(data) {
  if (data instanceof ReadableStream) return data;
  return new Blob([data]);
}
__name(toSource, "toSource");
function toIndex(value, name) {
  if (value === void 0) return;
  if (typeof value !== "number") {
    throw new TypeError(`expected \`${name}\` as a number, got ${typeof value}`);
  }
  if (Number.isNaN(value)) return 0;
  const x = Math.min(Math.max(value, -Number.MAX_SAFE_INTEGER), Number.MAX_SAFE_INTEGER);
  const rounded = Math.round(x);
  return (rounded - x === 0.5 && rounded % 2 ? rounded - 1 : rounded) + 0;
}
__name(toIndex, "toIndex");
var EntryRef = class {
  constructor(fs, url) {
    this.fs = fs;
    this.url = url;
  }
  fs;
  url;
  static {
    __name(this, "EntryRef");
  }
  /** the last name of the location, decoded */
  get name() {
    const path = this.url.pathname.replace(/\/+$/, "");
    return decodeURIComponent(path.slice(path.lastIndexOf("/") + 1));
  }
};
var FileRef = class _FileRef extends EntryRef {
  // `_slices` is absent for a reference not created by `slice()`
  constructor(fs, url, _slices) {
    super(fs, url);
    this._slices = _slices;
  }
  _slices;
  static {
    __name(this, "FileRef");
  }
  /**
   * Returns a reference to a range of the content, with the semantics of
   * `Blob.slice()`, relative to this reference. The range is resolved at each
   * read. Writing to a slice rejects with a `TypeError`.
   */
  slice(start, end) {
    const from = toIndex(start, "start") ?? 0;
    const to = toIndex(end, "end");
    return new _FileRef(this.fs, this.url, appendSlice(this._slices ?? [], from, to));
  }
  /**
   * Returns a stream of the current content. A failure of the provider,
   * including a missing file, errors the stream. The consumer owns each chunk.
   *
   * - `ifMatch`: the version of the whole file, also for a slice. The stream
   *   fails with `VersionMismatch` before any byte unless the location is a
   *   file of this version. A provider that can check no version makes the
   *   call throw `NotSupported`.
   */
  stream(options = {}) {
    const { ifMatch } = options;
    checkVersion(ifMatch);
    return this.fs["_read"](this.url, this._slices ?? [], ifMatch);
  }
  /** Reads the current content, with the options of `stream()`. */
  async bytes(options) {
    const chunks = [];
    let length = 0;
    const reader = this.stream(options).getReader();
    while (true) {
      const { done, value } = await reader.read();
      if (done) break;
      chunks.push(value);
      length += value.byteLength;
    }
    if (chunks.length === 1) {
      const { buffer, byteOffset } = chunks[0];
      if (buffer instanceof ArrayBuffer && byteOffset === 0 && buffer.byteLength === length) return new Uint8Array(buffer);
    }
    const result = new Uint8Array(length);
    let offset2 = 0;
    for (const chunk of chunks) {
      result.set(chunk, offset2);
      offset2 += chunk.byteLength;
    }
    return result;
  }
  /** Reads the current content, with the options of `stream()`. */
  async arrayBuffer(options) {
    return (await this.bytes(options)).buffer;
  }
  /** Reads the current content as UTF-8 text, with the options of `stream()`. A byte order mark is removed. */
  async text(options) {
    return new TextDecoder().decode(await this.bytes(options));
  }
  /** Reads the current content as UTF-8 text and parses it as JSON, with the options of `stream()`. */
  async json(options) {
    return JSON.parse(await this.text(options));
  }
  /**
   * Replaces the content, creating the file if it is missing. The parent
   * directory is not created. A stream is consumed by the provider, and an
   * error of the stream rejects the write. A symbolic link at the location
   * is followed, also a dangling one.
   *
   * - `mode`: the permission bits of the file, where the provider has them.
   * - `exclusive`: an existing file fails with `AlreadyExists`, checked when
   *   the file is created. It requires a provider with the capability
   *   `exclusive`.
   * - `atomic`: a reader observes either the previous or the complete new
   *   content, and an existing file keeps its permission bits unless `mode`
   *   is given. It requires a provider with the capability `atomic`; without
   *   `exclusive`, also one with the capability `exclusive`, `rename()` and
   *   `remove()`.
   * - `ifMatch`: the version of the file to be replaced, as `Stats.version`
   *   reports it. A missing file, an entry of another type or another version
   *   fails with `VersionMismatch`, and the file is not changed. It cannot be
   *   combined with `exclusive`. It requires a provider with the capability
   *   `conditional.write`, or with `conditional.stat`, by which the version is
   *   checked before the write, or before each rename of an atomic write
   *   composed by `@cordisjs/fs`. The latter does not exclude a change
   *   between the check and the write.
   *
   * With `exclusive` or `atomic`, a link that leads into another mount fails
   * with `CrossesDevices`.
   *
   * Resolves to the version of the written content, if the provider reports it.
   */
  async write(data, options = {}) {
    if (this._slices) {
      throw new TypeError(`cannot write a slice of ${this.url.href}`);
    }
    return this.fs["_write"](this.url, toSource(data), options);
  }
};
var DirRef = class _DirRef extends EntryRef {
  static {
    __name(this, "DirRef");
  }
  /** A copy of `url` with a trailing `/`. */
  constructor(fs, url) {
    url = new URL(url);
    assertLocation(url);
    if (!isHierarchical(url)) {
      throw new FsError("InvalidPath", url, `expected a location with a hierarchical path, got ${url.href}`);
    }
    if (!url.pathname.endsWith("/")) url.pathname += "/";
    super(fs, url);
  }
  /** Create a reference to a directory, resolving `path` against this directory. */
  dir(path) {
    return new _DirRef(this.fs, this.fs.resolve(path, this.url));
  }
  /** Create a reference to a file, resolving `path` against this directory. */
  file(path) {
    return new FileRef(this.fs, this.fs.resolve(path, this.url));
  }
  /**
   * List the entries of the directory in an unspecified order. The location
   * is routed when the iteration starts. Entries added or removed during the
   * iteration may or may not be listed. A failure, including a missing
   * location or a non-directory, is thrown from the iteration.
   */
  list() {
    return this.fs["_list"](this.url);
  }
};

// src/write.ts
var pattern = /^\.cordis-[0-9a-f]{12}\.tmp$/i;
function isTemporaryFile(name) {
  return pattern.test(name);
}
__name(isTemporaryFile, "isTemporaryFile");
function temporaryUrl(url, occupied) {
  const leaf = decodeURIComponent(url.pathname.slice(url.pathname.lastIndexOf("/") + 1)).replace(/[. ]+$/, "").toLowerCase();
  const bytes = crypto.getRandomValues(new Uint8Array(6));
  let id = bytes.reduce((value, byte) => value * 256 + byte, 0);
  for (; ; ) {
    const name = `.cordis-${id.toString(16).padStart(12, "0")}.tmp`;
    const candidate = new URL(name, url);
    if (name !== leaf && candidate.href !== occupied?.href) return candidate;
    id = (id + 1) % 2 ** 48;
  }
}
__name(temporaryUrl, "temporaryUrl");
async function createTemporary(dest, owns, create, attempts = {}) {
  let url = temporaryUrl(dest);
  while (true) {
    if (!owns(url)) throw new FsError("NotSupported", dest, `cannot stage a file in the mount of ${dest.href}`);
    try {
      await create(url);
      return url;
    } catch (error) {
      if (attempts.retried || !(error instanceof FsError) || error.code !== "AlreadyExists" || error.url?.href !== url.href) throw error;
      attempts.retried = true;
      url = temporaryUrl(dest, url);
    }
  }
}
__name(createTemporary, "createTemporary");
async function reserveFile(dest, provider, owns, mode) {
  const attempts = {};
  const empty = /* @__PURE__ */ __name((privateFile) => (url2) => provider.write(
    url2,
    new Blob([]).stream(),
    privateFile ? { exclusive: true, atomic: false, mode: 384 } : { exclusive: true, atomic: false }
  ), "empty");
  let url = await createTemporary(dest, owns, empty(mode !== void 0), attempts);
  if (mode !== void 0 || !provider.stat) return { url, mode };
  const stats = await provider.stat(url, { follow: false }).catch(() => void 0);
  if (stats?.mode === void 0 || stats.mode & 128) return { url, mode };
  try {
    await provider.remove(url, { recursive: false });
  } catch (error) {
    if (error instanceof FsError && error.code === "NotFound") throw error;
    let retained = error instanceof FsError && (error.code === "Busy" || error.code === "PermissionDenied");
    if (stats.ino !== void 0) {
      const entry = await provider.stat(url, { follow: false }).catch(() => void 0);
      retained = entry?.ino === stats.ino && entry.dev === stats.dev;
    }
    if (retained) await provider.remove(url, { recursive: false }).catch(() => {
    });
    throw error;
  }
  url = await createTemporary(dest, owns, empty(true), attempts);
  return { url, mode: stats.mode };
}
__name(reserveFile, "reserveFile");
async function lstat(url, provider) {
  try {
    return await provider.stat?.(url, { follow: false });
  } catch (error) {
    if (!(error instanceof FsError) || error.code !== "NotFound") throw error;
  }
}
__name(lstat, "lstat");
async function fileTarget(url, { prefix, provider }, mounts, owns, staged) {
  function assertStageable(dest2) {
    if (staged && !isHierarchical(dest2)) throw new FsError("NotSupported", url, `cannot stage a file beside ${dest2.href}`);
  }
  __name(assertStageable, "assertStageable");
  if (isHierarchical(url) && url.pathname.endsWith("/")) return { url };
  if (!provider.realpath) {
    assertStageable(url);
    return { url, stats: await lstat(url, provider) };
  }
  const atPath = prefix !== "" && !prefix.endsWith(":");
  const boundary = isHierarchical(url) ? atPath ? prefix : new URL("/", url).href : void 0;
  const parents = !!boundary && url.href.slice(boundary.length).includes("/");
  if (!(parents && (prefix !== "" || mounts > 1)) && provider.stat) {
    const stats = await lstat(url, provider);
    if (stats?.type !== "symlink") {
      assertStageable(url);
      return { url, stats };
    }
  }
  let { url: dest } = await provider.realpath(url);
  if (!owns(dest) && atPath && new URL(prefix).pathname !== "/") {
    const base = (await provider.realpath(new URL(prefix))).url.href.replace(/\/$/, "");
    if (dest.href === base) dest = new URL(prefix);
    else if (dest.href.startsWith(base + "/")) dest = new URL(prefix + dest.href.slice(base.length + 1));
  }
  if (!owns(dest)) {
    throw new FsError("CrossesDevices", url, `cannot write through ${url.href} into another mount at ${dest.href}`);
  }
  if (isHierarchical(dest) && dest.pathname.endsWith("/")) return { url: dest };
  assertStageable(dest);
  return { url: dest, stats: await lstat(dest, provider) };
}
__name(fileTarget, "fileTarget");

// src/watcher.ts
var Watcher = class {
  /** `connect` starts serving the watch, and returns a function that disposes it. */
  constructor(ctx, url, options, connect) {
    this.ctx = ctx;
    this.url = url;
    this.options = options;
    this.dispose = ctx.effect(() => {
      const disconnect = connect(this);
      return () => {
        this._closed = true;
        return disconnect();
      };
    }, "ctx.std.fs.watch()");
  }
  ctx;
  url;
  options;
  static {
    __name(this, "Watcher");
  }
  _hooks = { change: /* @__PURE__ */ new Set(), ready: /* @__PURE__ */ new Set(), error: /* @__PURE__ */ new Set() };
  _ready = false;
  _closed = false;
  /** Ends the watch. */
  dispose;
  /** Adds a listener, and returns a function that removes it. */
  on(name, listener) {
    const hooks = this._hooks[name];
    const hook = { listener };
    hooks.add(hook);
    if (name === "ready" && this._ready) {
      queueMicrotask(() => {
        if (!hook.removed && !this._closed) this._call(listener, []);
      });
    }
    return () => {
      hook.removed = true;
      hooks.delete(hook);
    };
  }
  /**
   * Reports an event, as the provider that serves the watch does. Only the
   * first `ready` is dispatched, so a provider that takes over the watch does
   * not report it again.
   */
  emit(name, ...args) {
    if (this._closed) return;
    if (name === "error") return this._error(args[0]);
    if (name === "change" && this._isTemporary(args[0])) return;
    if (name === "ready") {
      if (this._ready) return;
      this._ready = true;
    }
    this._dispatch(name, args);
  }
  _isTemporary(url) {
    if (url.href === this.url.href) return false;
    const path = url.pathname;
    return isTemporaryFile(path.slice(path.lastIndexOf("/") + 1));
  }
  // An event reaches the hooks taken when it is dispatched.
  _dispatch(name, args) {
    for (const hook of [...this._hooks[name]]) {
      if (!hook.removed) this._call(hook.listener, args);
    }
  }
  _call(listener, args) {
    (async () => listener(...args))().catch((error) => this._error(error));
  }
  _error(error) {
    if (this._closed) return;
    const hooks = this._hooks.error;
    if (!hooks.size) return this.ctx.logger.warn(error);
    for (const hook of [...hooks]) {
      if (hook.removed) continue;
      (async () => hook.listener(error))().catch((error2) => this.ctx.logger.warn(error2));
    }
  }
};

// src/filter.ts
import picomatch from "picomatch";
function contains(base, path) {
  return !base || path === base || path.startsWith(base + "/");
}
__name(contains, "contains");
function matchesUpward(match, path) {
  for (let end = path.length; end > 0; end = path.lastIndexOf("/", end - 1)) {
    if (match(path.slice(0, end))) return true;
  }
  return false;
}
__name(matchesUpward, "matchesUpward");
function normalize(pattern2) {
  if (pattern2.startsWith("/")) return;
  const segments = [];
  for (const segment of pattern2.split("/")) {
    if (!segment || segment === ".") continue;
    if (segment !== "..") {
      segments.push(segment);
    } else if (!segments.pop()) {
      return;
    }
  }
  return segments.join("/") || ".";
}
__name(normalize, "normalize");
function createFilter(filter) {
  if (typeof filter === "function") return filter;
  const rules = filter.map((entry) => {
    const negated = entry.startsWith("!");
    const pattern2 = normalize(negated ? entry.slice(1) : entry);
    if (pattern2 === void 0) {
      throw new TypeError(`filter entry ${JSON.stringify(entry)} leads outside the watched directory`);
    }
    const { base } = picomatch.scan(pattern2, { unescape: true });
    return {
      negated,
      // `.` is the watched directory, which no path below it matches.
      // `posix` makes `[!...]` a negated bracket expression, as in POSIX.
      match: pattern2 === "." ? () => true : picomatch(pattern2, { posix: true }),
      base: base === "." ? "" : base,
      upward: true
    };
  });
  for (let index = rules.length - 1; index >= 0 && rules[index].negated; index--) {
    rules[index].upward = false;
  }
  return (path, isDirectory) => {
    let index = rules.length;
    while (index--) {
      const { match, upward } = rules[index];
      if (upward ? matchesUpward(match, path) : match(path)) break;
    }
    if (index >= 0 && !rules[index].negated) return true;
    return isDirectory && rules.some(({ negated, base }, i) => {
      return i > index && !negated && (contains(base, path) || contains(path, base));
    });
  };
}
__name(createFilter, "createFilter");

// src/index.ts
var accessModes = ["write"];
function normalizePrefix(prefix) {
  if (prefix === "") return "";
  if (typeof prefix === "string" && /^[a-zA-Z][a-zA-Z\d+.-]*:$/.test(prefix)) {
    return prefix.toLowerCase();
  }
  const url = new URL(prefix);
  assertLocation(url);
  return url.href.endsWith("/") ? url.href : url.href + "/";
}
__name(normalizePrefix, "normalizePrefix");
var RENAME_RETRIES = 10;
var RENAME_BACKOFF = 20;
function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}
__name(sleep, "sleep");
function isCode(error, code) {
  return error instanceof FsError && error.code === code;
}
__name(isCode, "isCode");
function hasVersionedStat(provider) {
  return !!(provider.capabilities?.conditional?.stat && provider.stat);
}
__name(hasVersionedStat, "hasVersionedStat");
function getWorkingDirectory() {
  if (typeof process === "undefined") return;
  return pathToFileURL(process.cwd() + "/");
}
__name(getWorkingDirectory, "getWorkingDirectory");
function toBaseUrl(input, base) {
  let url;
  try {
    url = resolvePath(input, base);
    new URL(".", url);
    if (!url.pathname.endsWith("/")) url.pathname += "/";
    url.search = "";
    url.hash = "";
    assertLocation(url);
  } catch (error) {
    throw new TypeError(`invalid base URL ${JSON.stringify(input)}`, { cause: error });
  }
  return url.href;
}
__name(toBaseUrl, "toBaseUrl");
function toKey(url) {
  return url.href.slice(0, url.href.length - url.hash.length - url.search.length).replace(/\/+$/, "");
}
__name(toKey, "toKey");
function contains2(base, url) {
  if (!isHierarchical(base) || !isHierarchical(url)) return base.href === url.href;
  const prefix = toKey(base);
  const key = toKey(url);
  return key === prefix || key.startsWith(prefix + "/");
}
__name(contains2, "contains");
function fileSize(stats) {
  if (stats.type === "file" && Number.isSafeInteger(stats.size) && stats.size >= 0) return stats.size;
}
__name(fileSize, "fileSize");
function deferred(open) {
  const state = { cancelled: false, requested: false };
  let controller;
  let reader;
  let reason;
  let opened;
  let cancelling;
  let pulling = false;
  let ended = false;
  let closed = false;
  function close() {
    if (closed || state.cancelled) return;
    closed = true;
    controller.close();
  }
  __name(close, "close");
  return new ReadableStream({
    start(value) {
      controller = value;
      opened = (async () => {
        const source = await open(state);
        if (!source) return;
        if (state.cancelled) {
          cancelling = source.cancel(reason);
          return;
        }
        reader = source.getReader();
        reader.closed.then(() => {
          ended = true;
          if (!pulling) close();
        }, (error) => controller.error(error));
      })();
      return opened;
    },
    async pull() {
      pulling = true;
      let result;
      try {
        result = await reader.read();
      } finally {
        pulling = false;
      }
      const { done, value } = result;
      if (state.cancelled || closed) return;
      if (!done) controller.enqueue(value);
      if (done || ended) close();
    },
    cancel(value) {
      state.cancelled = true;
      reason = value;
      if (reader) return reader.cancel(value);
      if (state.requested) return opened.then(() => cancelling, () => {
      });
    }
  }, { highWaterMark: 0 });
}
__name(deferred, "deferred");
async function primed(stream) {
  const reader = stream.getReader();
  async function read() {
    try {
      const chunk = await reader.read();
      if (chunk.done) reader.releaseLock();
      return chunk;
    } catch (error) {
      reader.releaseLock();
      throw error;
    }
  }
  __name(read, "read");
  const first = await read();
  return new ReadableStream({
    start(controller) {
      if (first.done) return controller.close();
      controller.enqueue(first.value);
    },
    async pull(controller) {
      const { done, value } = await read();
      if (done) return controller.close();
      controller.enqueue(value);
    },
    cancel(reason) {
      const pending = reader.cancel(reason);
      reader.releaseLock();
      return pending;
    }
  }, { highWaterMark: 0 });
}
__name(primed, "primed");
var Fs = class extends Service {
  static {
    __name(this, "Fs");
  }
  _mounts = /* @__PURE__ */ new Map();
  /** the connection that serves each watch, if any */
  _watchers = /* @__PURE__ */ new Map();
  config;
  constructor(ctx, config = {}) {
    super(ctx, "std:fs");
    const { baseUrl } = config;
    const cwd = baseUrl === void 0 || !isUrl(baseUrl) ? getWorkingDirectory() : void 0;
    const value = baseUrl ?? cwd?.href;
    this.config = { ...config, baseUrl: value === void 0 ? void 0 : toBaseUrl(value, cwd) };
  }
  /**
   * The base URL of paths, which names a directory: its path ends with `/`,
   * and it has no query or fragment. The `baseUrl` of the config is followed
   * by that of each intercept, from the outermost to the innermost, which is
   * resolved against the result of the preceding ones. Without a base URL,
   * only absolute URLs are locations.
   */
  get baseUrl() {
    const { baseUrl } = this[Service.resolveIntercept]();
    return baseUrl === void 0 ? void 0 : new URL(baseUrl);
  }
  [Service.mergeIntercept](...values) {
    let baseUrl = this.config.baseUrl;
    for (const value of values) {
      if (value?.baseUrl === void 0) continue;
      baseUrl = toBaseUrl(value.baseUrl, baseUrl === void 0 ? void 0 : new URL(baseUrl));
    }
    return { ...Object.assign({}, ...values), baseUrl };
  }
  /**
   * Mount a provider at a scheme, such as `s3:`, at a URL, such as
   * `file:///`, or at the empty string, which contains every location. A
   * location goes to the provider of the longest prefix that contains it, so a
   * provider at the empty string serves the locations of no other mount, and
   * no location fails with `NoProvider` while it is mounted. The mount ends
   * with the calling fiber.
   *
   * Every watch follows the routing: a change of the mounts moves it to the
   * provider its location goes to, and a watch without a provider is resumed
   * once one is mounted. Changes while a watch has no provider are not reported.
   */
  mount(prefix, provider) {
    const key = normalizePrefix(prefix);
    return this.ctx.effect(() => {
      if (this._mounts.has(key)) {
        throw new Error(`a provider is already mounted at ${key}`);
      }
      this._mounts.set(key, { prefix: key, provider });
      this._reroute();
      return () => {
        this._mounts.delete(key);
        return this._reroute();
      };
    }, "ctx.std.fs.mount()");
  }
  /**
   * Resolve a location, as `Path` describes it, against `base`, which names a
   * directory and defaults to `baseUrl`. A location that cannot be resolved,
   * such as a path without a base URL, or a URL with a hierarchical path and a
   * query, a fragment, an encoded `/` or an invalid percent-encoding, throws an
   * `FsError` with the code `InvalidPath`. A URL with an opaque path, such as a
   * `data:` URL, is left to its provider.
   */
  resolve(path, base = this.baseUrl) {
    const url = resolvePath(path, base);
    assertLocation(url);
    return url;
  }
  _match(url) {
    let result;
    for (const mount of this._mounts.values()) {
      const matches = mount.prefix.endsWith(":") ? url.protocol === mount.prefix : url.href.startsWith(mount.prefix) || url.href + "/" === mount.prefix;
      if (matches && (!result || mount.prefix.length > result.prefix.length)) result = mount;
    }
    return result;
  }
  _route(url) {
    const mount = this._match(url);
    if (!mount) throw new FsError("NoProvider", url, `no provider is mounted for ${url.href}`);
    return mount;
  }
  _provider(url, name, mount = this._route(url)) {
    if (!mount.provider[name]) {
      throw new FsError("NotSupported", url, `the provider mounted at ${mount.prefix} does not support ${name}()`);
    }
    return mount.provider;
  }
  _connect(watcher, mount) {
    const { provider, prefix } = mount;
    if (!provider.watch) {
      throw new FsError("NotSupported", watcher.url, `the provider mounted at ${prefix} does not support watch()`);
    }
    const dispose = provider.watch(watcher);
    this._watchers.set(watcher, { mount, dispose });
  }
  // The provider watch is disposed at once, and reports no more events.
  async _disconnect(watcher) {
    const connection = this._watchers.get(watcher);
    if (!connection) return;
    this._watchers.set(watcher, void 0);
    await connection.dispose();
  }
  _reroute() {
    const stops = [];
    for (const [watcher, connection] of this._watchers) {
      const mount = this._match(watcher.url);
      if (mount === connection?.mount) continue;
      stops.push(this._disconnect(watcher).catch((error) => watcher.emit("error", error)));
      if (!mount) {
        this.ctx.logger.debug("watch of %s is suspended without a provider", watcher.url.href);
        continue;
      }
      try {
        this._connect(watcher, mount);
      } catch (error) {
        watcher.emit("error", error);
      }
    }
    return Promise.all(stops).then(() => {
    });
  }
  /** Create a reference to a file. The location is resolved now, and routed at each operation. */
  file(path) {
    return new FileRef(this, this.resolve(path));
  }
  /**
   * Create a reference to a directory. The location is resolved now, with a
   * trailing `/`, and routed at each operation. A URL with an opaque path
   * fails with `InvalidPath`.
   */
  dir(path) {
    return new DirRef(this, this.resolve(path));
  }
  // 1. Without slices or the range capability, the chain is applied to a whole read.
  // 2. A single slice with accepted bounds is read as a range, without `stat()`.
  // 3. Otherwise, a size from `stat()` resolves the chain to one range. Without
  //    a size, the first slice is read as a range if its bounds are accepted,
  //    and the rest of the chain is applied to the stream.
  //
  // With `ifMatch`, a provider with the capability `conditional.read` checks
  // the version at the final read. Otherwise, the version is checked by a
  // versioned `stat()` before the read, which also gives the size for 3. A
  // `stat()` that does not report versions is not queried for a size, as the
  // size may belong to another version.
  _read(url, slices, ifMatch) {
    const mount = this._route(url);
    const provider = this._provider(url, "read", mount);
    const { range: range2, conditional } = provider.capabilities ?? {};
    const versioned = hasVersionedStat(provider);
    const native = ifMatch !== void 0 && !!conditional?.read;
    if (ifMatch !== void 0 && !native && !versioned) {
      throw new FsError("NotSupported", url, `the provider mounted at ${mount.prefix} cannot read ${url.href} conditionally`);
    }
    const stat = /* @__PURE__ */ __name(async () => {
      const stats = await provider.stat(url, { follow: true });
      if (ifMatch !== void 0) matchVersion(url, stats, ifMatch, mount.prefix);
      return stats;
    }, "stat");
    return deferred(async (state) => {
      const read = /* @__PURE__ */ __name(async (options, rest2) => {
        state.requested = true;
        const { stream } = await provider.read(url, native ? { ...options, ifMatch } : { ...options });
        return rest2.reduce(sliceStream, stream);
      }, "read");
      const precheck = ifMatch !== void 0 && !native;
      if (!range2 || !slices.length) {
        if (precheck) await stat();
        if (state.cancelled) return;
        return read({}, slices);
      }
      const [first, ...rest] = slices;
      const canReadFirst = range2 === "signed" || (first.start ?? 0) >= 0 && (first.end ?? 0) >= 0;
      if (canReadFirst && !rest.length) {
        if (precheck) await stat();
        if (state.cancelled) return;
        return read(first, []);
      }
      let size;
      if (ifMatch !== void 0) {
        if (versioned) size = fileSize(await stat());
      } else if (provider.stat) {
        size = await stat().then(fileSize, () => void 0);
      }
      if (state.cancelled) return;
      if (size !== void 0) return read(resolveSlices(slices, size), []);
      return canReadFirst ? read(first, rest) : read({}, slices);
    });
  }
  // A blob is read by a new stream for each attempt. The stream of a failed
  // attempt, or an unread stream, is cancelled without waiting, as the
  // cancellation of one branch of a tee remains pending until the consumer
  // of the other branch finishes.
  async _write(url, data, options) {
    try {
      checkVersion(options.ifMatch);
      if (options.exclusive && options.ifMatch !== void 0) {
        throw new TypeError("cannot combine `exclusive` with `ifMatch`");
      }
      this._provider(url, "write");
      return await this._writeFile(url, options, data instanceof Blob, async (mount, dest, options2) => {
        const body = data instanceof Blob ? data.stream() : data;
        try {
          return await this._provider(dest, "write", mount).write(dest, body, options2);
        } catch (error) {
          if (body !== data) body.cancel(error).catch(() => {
          });
          throw error;
        }
      });
    } catch (error) {
      if (!(data instanceof Blob)) data.cancel(error).catch(() => {
      });
      throw error;
    }
  }
  // A write or a file copy to `url`, which `transfer` performs at a location
  // of the mount of `url`. A `retryable` transfer can be performed again, and
  // transfers the same content each time. Without the capability `atomic`,
  // an atomic write transfers the content to an exclusively created temporary
  // file beside the destination, and renames it over the destination. A
  // transfer that is not retryable goes to an empty temporary file created
  // before. The temporary file is removed on a failure.
  //
  // With `ifMatch`, a provider with the capability `conditional.write`
  // checks the version of a direct write. Otherwise, the version of the
  // destination is checked through a versioned `stat()` before a direct
  // write, and before each rename of a staged one.
  async _writeFile(url, options, retryable, transfer) {
    const mount = this._route(url);
    const { provider } = mount;
    const { atomic, exclusive, mode, ifMatch } = options;
    if (exclusive && !provider.capabilities?.exclusive) {
      throw new FsError("NotSupported", url, `the provider mounted at ${mount.prefix} does not create a file exclusively`);
    }
    const staged = !!atomic && !provider.capabilities?.atomic;
    if (staged && (exclusive || !provider.capabilities?.exclusive || !provider.rename || !provider.remove)) {
      throw new FsError("NotSupported", url, `cannot atomically ${exclusive ? "create" : "replace"} a file at ${url.href}`);
    }
    const native = ifMatch !== void 0 && !staged && !!provider.capabilities?.conditional?.write;
    if (ifMatch !== void 0 && !native && !hasVersionedStat(provider)) {
      throw new FsError("NotSupported", url, `the provider mounted at ${mount.prefix} cannot write ${url.href} conditionally`);
    }
    const check = /* @__PURE__ */ __name(async (dest2, follow) => {
      let stats2;
      try {
        stats2 = await provider.stat(dest2, { follow });
      } catch (error) {
        if (!isCode(error, "NotFound")) throw error;
      }
      matchVersion(dest2, stats2, ifMatch, mount.prefix);
    }, "check");
    const forwarded = { exclusive: !!exclusive, atomic: !!atomic && !staged };
    if (mode !== void 0) forwarded.mode = mode;
    if (native) forwarded.ifMatch = ifMatch;
    if (!staged && !(exclusive && provider.realpath)) {
      if (ifMatch !== void 0 && !native) {
        if (isHierarchical(url) && url.pathname.endsWith("/")) {
          throw new FsError("IsADirectory", url, `expected a file at ${url.href}`);
        }
        await check(url, true);
      }
      return await transfer(mount, url, forwarded) ?? {};
    }
    const owns = /* @__PURE__ */ __name((location) => this._match(location) === mount, "owns");
    const { url: dest, stats } = await fileTarget(url, mount, this._mounts.size, owns, staged).catch((error) => {
      if (ifMatch !== void 0 && isCode(error, "NotFound")) matchVersion(url, void 0, ifMatch, mount.prefix);
      throw error;
    });
    if (isHierarchical(dest) && dest.pathname.endsWith("/")) {
      throw new FsError("IsADirectory", url, `expected a file at ${dest.href}`);
    }
    if (ifMatch !== void 0) matchVersion(dest, stats, ifMatch, mount.prefix);
    if (stats?.type === "directory") throw new FsError("IsADirectory", url, `expected a file at ${dest.href}`);
    if (exclusive && stats) throw new FsError("AlreadyExists", dest, `file already exists: ${dest.href}`);
    if (!staged) return await transfer(mount, dest, forwarded) ?? {};
    if (stats && stats.type !== "file") throw new FsError("NotSupported", url, `cannot replace a ${stats.type} at ${dest.href}`);
    if (stats && provider.access) await provider.access(dest, "write");
    const staging = provider;
    let temporary;
    if (retryable) {
      const finalMode = mode ?? stats?.mode;
      temporary = await createTemporary(dest, owns, (url2) => {
        const options2 = { exclusive: true, atomic: false };
        return transfer(mount, url2, finalMode === void 0 ? options2 : { ...options2, mode: finalMode });
      });
    } else {
      const writer = this._provider(dest, "write", mount);
      const reservation = await reserveFile(dest, writer, owns, mode ?? stats?.mode);
      temporary = reservation.url;
      if (reservation.mode !== void 0) forwarded.mode = reservation.mode;
    }
    try {
      if (!retryable) await transfer(mount, temporary, forwarded);
      for (let retries = 0; ; retries++) {
        if (ifMatch !== void 0) await check(dest, false);
        try {
          await staging.rename(temporary, dest);
          return {};
        } catch (error) {
          if (retries >= RENAME_RETRIES || !isCode(error, "Busy")) throw error;
        }
        await sleep(RENAME_BACKOFF * (retries + 1));
      }
    } catch (error) {
      await staging.remove(temporary, { recursive: false }).catch(() => {
      });
      throw error;
    }
  }
  /**
   * Resolve unless the operation is known to be denied: a missing location
   * rejects with `NotFound`, and a denial by the storage with `PermissionDenied`.
   */
  async access(path, mode) {
    if (!accessModes.includes(mode)) {
      throw new TypeError(`expected an access mode of ${accessModes.map((mode2) => JSON.stringify(mode2)).join(", ")}, got ${JSON.stringify(mode)}`);
    }
    const url = this.resolve(path);
    return this._provider(url, "access").access(url, mode);
  }
  /**
   * Rename an entry. An existing file at `dest` is atomically replaced; a non-empty
   * directory fails with `DirectoryNotEmpty`. Locations of two different
   * mounts fail with `CrossesDevices`.
   */
  async rename(src, dest) {
    const from = this.resolve(src);
    const to = this.resolve(dest);
    const mount = this._route(from);
    if (this._route(to) !== mount) {
      throw new FsError("CrossesDevices", from, `cannot rename ${from.href} to ${to.href} of another mount`);
    }
    return this._provider(from, "rename", mount).rename(from, to);
  }
  /**
   * Remove a file or an empty directory, or with `recursive` a directory with
   * every entry below it. A symbolic link is removed itself, also when named
   * with a trailing separator or with `recursive`, and its target is not
   * touched. With `force`, a missing location is not an error.
   */
  async remove(path, options = {}) {
    const url = this.resolve(path);
    try {
      await this._provider(url, "remove").remove(url, { recursive: !!options.recursive });
    } catch (error) {
      if (options.force && error instanceof FsError && error.code === "NotFound") return;
      throw error;
    }
  }
  /**
   * Report the metadata of an entry. A symbolic link is followed unless
   * `follow` is `false`, which reports the link itself. A trailing separator
   * requires a directory, and follows a link in the last component also with
   * `follow: false`. A missing location fails with `NotFound`.
   */
  async stat(path, options = {}) {
    const url = this.resolve(path);
    return this._provider(url, "stat").stat(url, { follow: options.follow ?? true });
  }
  /**
   * Resolve to `false` where `stat()` fails with `NotFound` or
   * `NotADirectory`, to `true` where it succeeds, and reject with any other
   * error of `stat()`.
   */
  async exists(path) {
    try {
      await this.stat(path);
      return true;
    } catch (error) {
      if (error instanceof FsError && (error.code === "NotFound" || error.code === "NotADirectory")) return false;
      throw error;
    }
  }
  /**
   * List the entries of a directory, as `ctx.std.fs.dir(path).list()` does. A
   * failure, including an invalid path, is thrown from the iteration.
   */
  async *readdir(path) {
    yield* this.dir(path).list();
  }
  async *_list(url) {
    url = new URL(url);
    for await (const { name, type } of this._provider(url, "readdir").readdir(url)) {
      const location = resolvePath([name], url);
      const entry = type === "file" ? new FileRef(this, location) : type === "directory" ? new DirRef(this, location) : new EntryRef(this, location);
      yield Object.defineProperty(entry, "type", { value: type, enumerable: true });
    }
  }
  /**
   * Create a directory whose parent exists. An existing entry fails with
   * `AlreadyExists`, and a missing parent with `NotFound`. With `recursive`,
   * missing parents are created and an existing directory, also through a
   * link, is not an error; an existing non-directory still fails with
   * `AlreadyExists`.
   */
  async mkdir(path, options = {}) {
    const url = this.resolve(path);
    return this._provider(url, "mkdir").mkdir(url, { recursive: !!options.recursive });
  }
  /**
   * Create a symbolic link at `path` that stores `target` as given. A relative
   * target is relative to the directory of the link. An existing entry at
   * `path` fails with `AlreadyExists`.
   */
  async symlink(target, path) {
    if (typeof target !== "string") {
      throw new TypeError(`expected the target of a link as a string, got ${typeof target}`);
    }
    const url = this.resolve(path);
    return this._provider(url, "symlink").symlink(target, url);
  }
  /** Return the target of a symbolic link as stored. An entry of another type fails with `NotALink`. */
  async readlink(path) {
    const url = this.resolve(path);
    const { target } = await this._provider(url, "readlink").readlink(url);
    return target;
  }
  /**
   * Copy a file, or with `recursive` a directory with every entry below it,
   * also between two mounts. The parent of `dest` is not created. The
   * permission bits of a file are copied where both providers have them;
   * times and other metadata are not copied.
   *
   * - An existing file at `dest` is replaced. A link at `dest` is followed,
   *   including a dangling link.
   * - A file onto an existing directory fails with `IsADirectory`, a
   *   directory onto an existing file with `NotADirectory`, and a directory
   *   onto an existing directory merges the entries.
   * - A symbolic link is copied as a link with the same target.
   * - A `dest` at or below `src` fails with `InvalidPath` before any I/O.
   *
   * Options:
   *
   * - `dereference`: a link is copied as what it points to.
   * - `exclusive`, `atomic`: a file is copied as `FileRef.write()` writes with
   *   them. With `atomic`, a directory, or a link copied as a link, fails with
   *   `NotSupported` before any change.
   *
   * A failure stops the copy, and keeps what has been copied before it.
   */
  async copy(src, dest, options = {}) {
    if (options.ifMatch !== void 0) {
      throw new TypeError("cannot copy with `ifMatch`");
    }
    const from = this.resolve(src);
    const to = this.resolve(dest);
    if (contains2(from, to)) {
      throw new FsError("InvalidPath", to, `cannot copy ${from.href} to ${to.href} at or below itself`);
    }
    const { recursive = false, exclusive = false, dereference = false, atomic = false } = options;
    const stats = await this.stat(from, { follow: dereference });
    await this._copy(from, to, stats.type, { recursive, exclusive, dereference, atomic }, stats);
  }
  // `stats` of the source, if they have been obtained
  async _copy(from, to, type, options, stats) {
    if (options.atomic && type !== "file") {
      throw new FsError("NotSupported", from, `cannot atomically copy a ${type} at ${from.href}`);
    }
    if (type === "symlink") return this._copyLink(from, to, options);
    if (type === "directory") return this._copyDirectory(from, to, options);
    if (type !== "file") {
      throw new FsError("NotSupported", from, `cannot copy ${from.href}, which is neither a file, a directory nor a link`);
    }
    const source = this._route(from);
    const retryable = this._route(to) === source && !!source.provider.copy;
    if (!retryable) {
      this._provider(from, "read", source);
      this._provider(to, "write");
    }
    await this._writeFile(to, { ...options, mode: stats?.mode }, retryable, async (mount, dest, writeOptions) => {
      const { mode: destinationMode, ...transfer } = writeOptions;
      if (mount === source && mount.provider.copy) {
        return mount.provider.copy(from, dest, transfer);
      }
      const target = this._provider(dest, "write", mount);
      const mode = (stats ?? await this.stat(from)).mode ?? destinationMode;
      const { stream } = await this._provider(from, "read", source).read(from, {});
      const body = await primed(stream);
      try {
        await target.write(dest, body, mode === void 0 ? transfer : { ...transfer, mode });
      } catch (error) {
        body.cancel(error).catch(() => {
        });
        throw error;
      }
    });
  }
  async _copyDirectory(from, to, options) {
    if (!options.recursive) {
      throw new FsError("IsADirectory", from, `cannot copy the directory ${from.href} without \`recursive\``);
    }
    const entries = [];
    for await (const entry of this._list(from)) entries.push(entry);
    const existing = await this._statIfExists(to, true);
    if (!existing) {
      await this.mkdir(to);
    } else if (existing.type !== "directory") {
      throw new FsError("NotADirectory", to, `cannot copy the directory ${from.href} onto the non-directory ${to.href}`);
    }
    for (const { name, url, type } of entries) {
      const stats = type === "symlink" && options.dereference ? await this.stat(url) : void 0;
      await this._copy(url, resolvePath([name], to), stats?.type ?? type, options, stats);
    }
  }
  async _copyLink(from, to, options) {
    const provider = this._provider(to, "symlink");
    const target = await this.readlink(from);
    const existing = await this._statIfExists(to, false);
    if (existing?.type === "directory") {
      throw new FsError("IsADirectory", to, `cannot copy the link ${from.href} onto the directory ${to.href}`);
    }
    if (existing) {
      if (options.exclusive) {
        throw new FsError("AlreadyExists", to, `cannot copy ${from.href} onto the existing ${to.href}`);
      }
      await this.remove(to);
    }
    await provider.symlink(target, to);
  }
  // the metadata of `url`, or `undefined` for a missing location
  async _statIfExists(url, follow) {
    try {
      return await this.stat(url, { follow });
    } catch (error) {
      if (error instanceof FsError && error.code === "NotFound") return;
      throw error;
    }
  }
  /** Watch a file or a directory. The watch ends with the calling fiber. */
  watch(path, options = {}) {
    const url = this.resolve(path);
    const mount = this._route(url);
    return new Watcher(this.ctx, url, options, (watcher) => {
      this._connect(watcher, mount);
      return async () => {
        const connection = this._watchers.get(watcher);
        this._watchers.delete(watcher);
        await connection?.dispose();
      };
    });
  }
};
var BaseFs = class {
  constructor(ctx, config) {
    this.ctx = ctx;
    ctx.std.fs.mount(config.mount, this);
  }
  ctx;
  static {
    __name(this, "BaseFs");
  }
  static inject = ["std:fs"];
};
var index_default = Fs;
export {
  BaseFs,
  DirRef,
  EntryRef,
  FileRef,
  Fs,
  FsError,
  Watcher,
  createFilter,
  index_default as default
};
