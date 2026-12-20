import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { join, relative, resolve } from "node:path";

export function createFsBackend(root) {
  let reads = 0;
  let writes = 0;
  let deletes = 0;
  const safePath = (...parts) => {
    const target = resolve(root, ...parts);
    const rel = relative(root, target);
    if (rel.startsWith("..") || rel.includes("\0")) throw new Error(`escaped root: ${target}`);
    return target;
  };
  return {
    counts: () => ({ reads, writes, deletes }),
    resetCounts: () => {
      reads = 0;
      writes = 0;
      deletes = 0;
    },
    async listDirs() {
      if (!existsSync(root)) return [];
      return readdirSync(root, { withFileTypes: true }).filter((entry) => entry.isDirectory()).map((entry) => entry.name);
    },
    async listFiles(dirName) {
      const dir = safePath(dirName);
      if (!existsSync(dir)) return [];
      return readdirSync(dir, { withFileTypes: true })
        .filter((entry) => entry.isFile())
        .map((entry) => ({ name: entry.name, bytes: statSync(join(dir, entry.name)).size }));
    },
    async readText(dirName, fileName) {
      reads += 1;
      const target = safePath(dirName, fileName);
      return existsSync(target) ? readFileSync(target, "utf8") : null;
    },
    async writeText(dirName, fileName, content) {
      writes += 1;
      mkdirSync(safePath(dirName), { recursive: true });
      writeFileSync(safePath(dirName, fileName), content, "utf8");
      return Buffer.byteLength(content, "utf8");
    },
    async deleteFile(dirName, fileName) {
      deletes += 1;
      const target = safePath(dirName, fileName);
      if (existsSync(target)) rmSync(target, { force: true });
    },
    async deleteDir(dirName) {
      deletes += 1;
      const dir = safePath(dirName);
      if (existsSync(dir)) rmSync(dir, { recursive: true, force: true });
    },
    async deleteRoot() {
      deletes += 1;
      if (existsSync(root)) rmSync(root, { recursive: true, force: true });
    },
  };
}

export function createMemoryKeys() {
  const map = new Map();
  let reads = 0;
  let writes = 0;
  let removes = 0;
  return {
    map,
    counts: () => ({ reads, writes, removes }),
    resetCounts: () => {
      reads = 0;
      writes = 0;
      removes = 0;
    },
    async read(key) {
      reads += 1;
      return map.get(key) ?? null;
    },
    async write(key, value) {
      writes += 1;
      map.set(key, value);
    },
    async remove(key) {
      removes += 1;
      map.delete(key);
    },
  };
}

export function walkTree(root) {
  const entries = [];
  if (!existsSync(root)) return entries;
  const visit = (dir) => {
    for (const item of readdirSync(dir, { withFileTypes: true })) {
      const full = join(dir, item.name);
      entries.push({ full, name: item.name, isDir: item.isDirectory() });
      if (item.isDirectory()) visit(full);
    }
  };
  visit(root);
  return entries;
}

export function totalDiskBytes(root) {
  return walkTree(root)
    .filter((entry) => !entry.isDir)
    .reduce((sum, entry) => sum + statSync(entry.full).size, 0);
}

export function makeSession(id, title, extra = {}) {
  return {
    key: `claudeCode:${id}`,
    provider: "claudeCode",
    sessionId: id,
    title,
    cwd: `/Users/alice/private-repo/${id}`,
    light: "done",
    updatedAt: 1_700_000_000_000,
    remoteHost: null,
    lastReply: `Last reply for ${title}`,
    ...extra,
  };
}

export function makeMessage(seq, text) {
  return {
    id: `msg-${seq}`,
    seq,
    role: seq % 2 === 1 ? "user" : "assistant",
    blocks: [{ kind: "text", text }],
    timestamp: 1_700_000_000_000 + seq * 1000,
  };
}
