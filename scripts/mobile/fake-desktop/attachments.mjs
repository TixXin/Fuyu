import { createHash, randomBytes } from "node:crypto";
import { closeSync, existsSync, mkdirSync, openSync, renameSync, rmSync, writeSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve, sep } from "node:path";
import { fromBase64Url, toBase64Url } from "../../../packages/mobile-client/src/index.mjs";

const CHUNK_BYTES = 64 * 1024;
const DIRECT_LIMIT = 20 * 1024 * 1024;
const RELAY_LIMIT = 5 * 1024 * 1024;
const MAX_PER_PROMPT = 5;
const UNSAFE = /[\u0000-\u001f\u007f<>:"/\\|?*]/g;
const SAFE_EXT = /^\.[a-z0-9]{1,10}$/i;
const SAFE_SESSION = /^[A-Za-z0-9._:@-]+$/;
const fail = (code, message) => Object.assign(new Error(message ?? code), { code });

function safeDisplayName(raw) {
  const leaf = String(raw ?? "").split(/[\\/]/).pop() ?? "";
  const clean = leaf.replace(UNSAFE, "_").replace(/\.\.+/g, "_").trim().replace(/^[.\s]+|[.\s]+$/g, "");
  return (clean || "attachment").slice(0, 120);
}

function safeExt(raw, mime) {
  const leaf = String(raw ?? "").split(/[\\/]/).pop() ?? "";
  const dot = leaf.lastIndexOf(".");
  if (dot > 0 && SAFE_EXT.test(leaf.slice(dot))) return leaf.slice(dot).toLowerCase();
  const map = { "image/jpeg": ".jpg", "image/png": ".png", "image/webp": ".webp", "image/heic": ".heic", "application/pdf": ".pdf" };
  return map[String(mime ?? "").toLowerCase()] ?? "";
}

function sessionDirName(provider, sessionId) {
  const hex = createHash("sha256").update(`session-attachments|${provider}\u0000${sessionId}`).digest("hex").slice(0, 32);
  return `s-${hex}`;
}

export function createFakeAttachments(state, rootDir = join(tmpdir(), "fuyu-fake-desktop-attachments")) {
  const root = resolve(rootDir);
  const uploads = new Map();
  const ready = new Map();

  function assertInside(candidate) {
    const full = resolve(candidate);
    if (!full.startsWith(`${root}${sep}`)) throw fail("BAD_PARAMS", "path escapes root");
    return full;
  }

  function drop(item) {
    uploads.delete(item.id);
    try {
      closeSync(item.fd);
    } catch {
      undefined;
    }
    try {
      rmSync(item.part, { force: true });
    } catch {
      undefined;
    }
  }

  return {
    start({ provider, sessionId, name, bytes, mime = "application/octet-stream", kind = "file" }, context) {
      const deviceId = context.deviceId;
      const limit = context?.session?.link?.kind === "relay" ? RELAY_LIMIT : DIRECT_LIMIT;
      if (!provider || !sessionId || !SAFE_SESSION.test(sessionId) || sessionId.includes("..")) {
        throw fail("BAD_PARAMS", "invalid session ref");
      }
      if (!Number.isInteger(bytes) || bytes < 0) throw fail("BAD_PARAMS", "invalid bytes");
      if (bytes > limit) throw fail("TOO_LARGE", `attachments over ${limit} bytes are rejected`);
      const dir = assertInside(join(root, sessionDirName(provider, sessionId)));
      const id = toBase64Url(randomBytes(12));
      const part = assertInside(join(dir, `.part-${id}`));
      mkdirSync(dir, { recursive: true });
      const fd = openSync(part, "w");
      uploads.set(id, {
        id,
        deviceId,
        provider,
        sessionId,
        dir,
        name: safeDisplayName(name),
        ext: safeExt(name, mime),
        mime,
        kind: kind === "image" ? "image" : "file",
        bytes,
        received: 0,
        next: 0,
        fd,
        part,
      });
      return { upload: id, chunkBytes: CHUNK_BYTES, chunks: Math.ceil(bytes / CHUNK_BYTES), paceMs: 0, maxBytes: limit };
    },

    chunk({ upload, index, data }, { deviceId }) {
      const item = uploads.get(upload);
      if (!item || item.deviceId !== deviceId) throw fail("NOT_FOUND", "upload not found");
      if (index !== item.next) throw fail("BAD_PARAMS", `expected chunk ${item.next}`);
      const buf = fromBase64Url(data);
      const want = Math.min(CHUNK_BYTES, item.bytes - item.received);
      if (buf.length !== want) throw fail("BAD_PARAMS", "bad chunk length");
      writeSync(item.fd, buf);
      item.received += buf.length;
      item.next += 1;
      return { received: item.received, paceMs: 0 };
    },

    done({ upload }, { deviceId }) {
      const item = uploads.get(upload);
      if (!item || item.deviceId !== deviceId) throw fail("NOT_FOUND", "upload not found");
      if (item.received !== item.bytes) throw fail("BAD_PARAMS", "incomplete upload");
      uploads.delete(item.id);
      closeSync(item.fd);
      const fileName = `${Date.now()}-${randomBytes(8).toString("hex")}${item.ext}`;
      const finalPath = assertInside(join(item.dir, fileName));
      renameSync(item.part, finalPath);
      const attId = `att-${toBase64Url(randomBytes(12))}`;
      const stored = {
        id: attId,
        deviceId,
        provider: item.provider,
        sessionId: item.sessionId,
        name: item.name,
        path: finalPath,
        bytes: item.bytes,
        kind: item.kind,
        at: Date.now(),
      };
      ready.set(attId, stored);
      state.attachmentsLog.push(stored);
      console.log(`[attachment] ${item.sessionId} ${item.name} (${item.bytes}B) -> ${finalPath}`);
      return {
        attachment: { id: attId, name: item.name, bytes: item.bytes, kind: item.kind },
        item: { id: attId, name: item.name, size: item.bytes },
      };
    },

    cancel({ upload }, { deviceId }) {
      const item = uploads.get(upload);
      if (item && item.deviceId === deviceId) drop(item);
      return { cancelled: true };
    },

    resolveForPrompt(deviceId, ref, refs) {
      if (!Array.isArray(refs) || refs.length > MAX_PER_PROMPT) throw fail("BAD_PARAMS", "invalid attachments");
      const out = [];
      for (const entry of refs) {
        const stored = ready.get(entry?.id);
        if (!stored || stored.deviceId !== deviceId || stored.provider !== ref.provider || stored.sessionId !== ref.sessionId) {
          throw fail("ATTACHMENT_NOT_FOUND", "attachment not found");
        }
        if (!existsSync(stored.path)) throw fail("ATTACHMENT_EXPIRED", "attachment file missing");
        out.push(stored);
      }
      return out;
    },
  };
}
