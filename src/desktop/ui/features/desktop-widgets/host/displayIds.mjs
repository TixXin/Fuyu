import { createHmac, randomBytes } from "node:crypto";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const SALT_FILE = "display-id-salt";
const cachedSalts = new Map();

export function resolveDisplaySalt(dataDir) {
  const key = typeof dataDir === "string" && dataDir ? dataDir : "__ephemeral__";
  const hit = cachedSalts.get(key);
  if (hit) return hit;
  if (key !== "__ephemeral__") {
    const file = join(dataDir, SALT_FILE);
    try {
      const existing = readFileSync(file, "utf8").trim();
      if (existing.length >= 32) {
        cachedSalts.set(key, existing);
        return existing;
      }
    } catch {}
    const generated = randomBytes(32).toString("hex");
    try {
      mkdirSync(dataDir, { recursive: true });
      writeFileSync(file, `${generated}\n`, "utf8");
    } catch {}
    cachedSalts.set(key, generated);
    return generated;
  }
  const generated = randomBytes(32).toString("hex");
  cachedSalts.set(key, generated);
  return generated;
}

export function maskDisplayIdWithSalt(rawDisplayId, salt) {
  const digest = createHmac("sha256", salt).update(String(rawDisplayId)).digest("hex").slice(0, 20);
  return `disp_${digest}`;
}

export function formatInstanceForCaller(instance, hasSystemRead, maskDisplayId) {
  if (!instance || hasSystemRead) return instance;
  return {
    ...instance,
    display: maskDisplayId(instance.display),
  };
}

export function formatEventPayloadForCaller(payload, hasSystemRead, maskDisplayId) {
  if (!payload || hasSystemRead || !payload.instance) return payload;
  return {
    ...payload,
    instance: formatInstanceForCaller(payload.instance, false, maskDisplayId),
  };
}
