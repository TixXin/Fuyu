import { createHash, randomBytes } from "node:crypto";
import { chmodSync, existsSync, mkdirSync, readdirSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";
import { BINARY_MAX_BYTES, archiveKind, binaryTarget, binaryUrl } from "@fuyu/plugin-manifest";
import { extractEntry } from "./archive.mjs";

export const BIN_DIR = "bin";
export const INFO_SUFFIX = ".fuyu.json";
export const RETRY_AFTER_MS = 60_000;
const SHA256 = /^[0-9a-f]{64}$/;

function storeError(code, message) {
  return Object.assign(new Error(message), { code });
}

async function readCapped(response, limit) {
  const declared = Number(response.headers?.get?.("content-length"));
  if (declared > limit) throw storeError("too-large", `the download is ${declared} bytes, more than ${limit}`);
  const chunks = [];
  let total = 0;
  for await (const chunk of response.body) {
    total += chunk.length;
    if (total > limit) throw storeError("too-large", `the download is more than ${limit} bytes`);
    chunks.push(Buffer.from(chunk));
  }
  return Buffer.concat(chunks, total);
}

export class BinaryStore {
  constructor({ root, fetchImpl = (...args) => globalThis.fetch(...args), now = Date.now, platform = process.platform, arch = process.arch, maxBytes = BINARY_MAX_BYTES } = {}) {
    this.root = root;
    this.fetchImpl = fetchImpl;
    this.now = now;
    this.platform = platform;
    this.target = binaryTarget(platform, arch);
    this.maxBytes = maxBytes;
    this.pending = new Map();
    this.failures = new Map();
  }

  targetOf(spec) {
    const item = this.target ? spec?.targets?.[this.target] : null;
    return item && typeof item.sha256 === "string" && SHA256.test(item.sha256) ? item : null;
  }

  fileName(item) {
    const base = basename(item.path ?? item.file);
    return this.platform === "win32" && !base.toLowerCase().endsWith(".exe") ? `${base}.exe` : base;
  }

  pathOf(spec) {
    const item = this.targetOf(spec);
    return item ? join(this.root, item.sha256, this.fileName(item)) : null;
  }

  status(name, spec) {
    const item = this.targetOf(spec);
    if (!item) return { state: "unsupported", reason: `no ${this.target ?? `${this.platform}-${process.arch}`} build is declared` };
    const key = `${item.sha256}/${this.fileName(item)}`;
    if (existsSync(join(this.root, key))) return { state: "ready" };
    if (this.pending.has(key)) return { state: "downloading" };
    const failure = this.failures.get(key);
    return failure ? { state: "failed", reason: failure.reason } : { state: "missing" };
  }

  ensure(name, spec) {
    const item = this.targetOf(spec);
    if (!item) return Promise.reject(storeError("binary-unsupported", `${name} has no build for ${this.target ?? this.platform} in fuyu.binaries`));
    const key = `${item.sha256}/${this.fileName(item)}`;
    const file = join(this.root, item.sha256, this.fileName(item));
    if (existsSync(file)) return Promise.resolve(file);
    const running = this.pending.get(key);
    if (running) return running;
    const failure = this.failures.get(key);
    if (failure && this.now() - failure.at < RETRY_AFTER_MS) return Promise.reject(storeError("binary-unavailable", `${name} could not be downloaded: ${failure.reason}`));
    const job = this.download(spec, item)
      .then(() => {
        this.failures.delete(key);
        return file;
      })
      .catch((error) => {
        const reason = error?.message ?? String(error);
        this.failures.set(key, { at: this.now(), reason });
        throw storeError("binary-unavailable", `${name} could not be downloaded: ${reason}`);
      })
      .finally(() => this.pending.delete(key));
    this.pending.set(key, job);
    return job;
  }

  async download(spec, item) {
    const url = binaryUrl(spec, this.target);
    const response = await this.fetchImpl(url, { redirect: "follow" });
    if (!response?.ok) throw storeError("http", `GET ${url} answered ${response?.status ?? "nothing"}`);
    const data = await readCapped(response, this.maxBytes);
    const actual = createHash("sha256").update(data).digest("hex");
    if (actual !== item.sha256) throw storeError("sha256", `${item.file} has sha256 ${actual}, the manifest says ${item.sha256}`);
    const kind = item.path ? archiveKind(item.file) : null;
    const program = kind ? extractEntry(kind, data, item.path) : data;
    if (!program) throw storeError("archive", `${item.file} has no ${item.path}`);
    mkdirSync(this.root, { recursive: true });
    const temp = join(this.root, `.tmp-${item.sha256.slice(0, 16)}-${randomBytes(4).toString("hex")}`);
    const final = join(this.root, item.sha256);
    const name = this.fileName(item);
    try {
      mkdirSync(temp);
      writeFileSync(join(temp, name), program, { mode: 0o755 });
      if (this.platform !== "win32") chmodSync(join(temp, name), 0o755);
      const info = { url, file: item.file, path: item.path ?? null, sha256: item.sha256, programSha256: createHash("sha256").update(program).digest("hex"), at: new Date(this.now()).toISOString() };
      writeFileSync(join(temp, `${name}${INFO_SUFFIX}`), `${JSON.stringify(info, null, 2)}\n`);
      if (!existsSync(final)) renameSync(temp, final);
      else if (!existsSync(join(final, name))) {
        renameSync(join(temp, `${name}${INFO_SUFFIX}`), join(final, `${name}${INFO_SUFFIX}`));
        renameSync(join(temp, name), join(final, name));
      }
    } finally {
      rmSync(temp, { recursive: true, force: true });
    }
  }

  prune(keep) {
    const wanted = new Set(keep);
    let entries;
    try {
      entries = readdirSync(this.root, { withFileTypes: true });
    } catch {
      return [];
    }
    const removed = [];
    for (const entry of entries) {
      if (!entry.isDirectory()) continue;
      const stale = entry.name.startsWith(".tmp-") || (SHA256.test(entry.name) && !wanted.has(entry.name) && ![...this.pending.keys()].some((key) => key.startsWith(`${entry.name}/`)));
      if (!stale) continue;
      try {
        rmSync(join(this.root, entry.name), { recursive: true, force: true });
        removed.push(entry.name);
      } catch {
        continue;
      }
    }
    return removed;
  }
}
