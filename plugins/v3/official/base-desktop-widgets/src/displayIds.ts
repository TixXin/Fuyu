import { createHmac, randomBytes } from "node:crypto";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import type { PublicDesktopWidgetInstance } from "./types.ts";

const SALT_FILE = "display-id-salt";
const cachedSalts = new Map<string, string>();

export function resolveDisplaySalt(dataDir?: string | null): string {
  const key = typeof dataDir === "string" && dataDir ? dataDir : "__ephemeral__";
  const hit = cachedSalts.get(key);
  if (hit) return hit;
  if (key !== "__ephemeral__") {
    const file = join(key, SALT_FILE);
    try {
      const existing = readFileSync(file, "utf8").trim();
      if (existing.length >= 32) {
        cachedSalts.set(key, existing);
        return existing;
      }
    } catch {
      void 0;
    }
    const generated = randomBytes(32).toString("hex");
    try {
      mkdirSync(key, { recursive: true });
      writeFileSync(file, `${generated}\n`, "utf8");
    } catch {
      void 0;
    }
    cachedSalts.set(key, generated);
    return generated;
  }
  const generated = randomBytes(32).toString("hex");
  cachedSalts.set(key, generated);
  return generated;
}

export function maskDisplayIdWithSalt(rawDisplayId: string, salt: string): string {
  const digest = createHmac("sha256", salt).update(String(rawDisplayId)).digest("hex").slice(0, 20);
  return `disp_${digest}`;
}

export function formatInstanceForCaller(
  instance: PublicDesktopWidgetInstance,
  hasSystemRead: boolean,
  maskDisplayId: (rawDisplayId: string) => string,
): PublicDesktopWidgetInstance {
  if (!instance || hasSystemRead) return instance;
  return { ...instance, display: maskDisplayId(instance.display) };
}

export function formatEventPayloadForCaller<T extends Record<string, unknown>>(
  payload: T,
  hasSystemRead: boolean,
  maskDisplayId: (rawDisplayId: string) => string,
): T {
  if (!payload || hasSystemRead || !("instance" in payload) || !payload.instance) return payload;
  return {
    ...payload,
    instance: formatInstanceForCaller(payload.instance as PublicDesktopWidgetInstance, false, maskDisplayId),
  };
}
