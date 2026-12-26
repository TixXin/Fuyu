import { readdirSync, readFileSync, unlinkSync } from "node:fs";
import { join } from "node:path";
import { replaceFile } from "../../../../../packages/own-data-file/src/index.mjs";
import { MAX_RECORDS, cutoffDay, type HistoryRecord } from "./model.ts";

const HISTORY_DIR = "history";
const DAY_FILE = /^(\d{4}-\d{2}-\d{2})\.jsonl$/;

function parseRecord(line: string, day: string): HistoryRecord | null {
  try {
    const raw = JSON.parse(line) as Partial<HistoryRecord>;
    if (typeof raw.key !== "string" || typeof raw.provider !== "string" || typeof raw.sessionId !== "string") return null;
    return {
      day,
      key: raw.key,
      provider: raw.provider,
      sessionId: raw.sessionId,
      title: typeof raw.title === "string" ? raw.title : null,
      cwd: typeof raw.cwd === "string" ? raw.cwd : null,
      phase: typeof raw.phase === "string" ? raw.phase : "",
      model: typeof raw.model === "string" && raw.model ? raw.model : null,
      remoteHost: typeof raw.remoteHost === "string" ? raw.remoteHost : null,
      firstSeen: typeof raw.firstSeen === "number" ? raw.firstSeen : 0,
      updatedAt: typeof raw.updatedAt === "number" ? raw.updatedAt : 0,
    };
  } catch {
    return null;
  }
}

function merge(old: HistoryRecord | undefined, record: HistoryRecord): HistoryRecord {
  return {
    ...record,
    title: record.title ?? old?.title ?? null,
    cwd: record.cwd ?? old?.cwd ?? null,
    model: record.model ?? old?.model ?? null,
    firstSeen: old ? old.firstSeen : record.firstSeen,
  };
}

export class HistoryStore {
  private readonly dir: string;
  private readonly days = new Map<string, Map<string, HistoryRecord>>();
  private readonly dirty = new Set<string>();
  private readonly unread = new Set<string>();

  constructor(dataDir: string) {
    this.dir = join(dataDir, HISTORY_DIR);
  }

  listDays(): string[] {
    try {
      return readdirSync(this.dir)
        .map((name) => DAY_FILE.exec(name)?.[1])
        .filter((day): day is string => Boolean(day))
        .sort();
    } catch {
      return [];
    }
  }

  private read(day: string): Map<string, HistoryRecord> | null {
    const map = new Map<string, HistoryRecord>();
    let content: string;
    try {
      content = readFileSync(join(this.dir, `${day}.jsonl`), "utf8");
    } catch (error) {
      return (error as { code?: string } | null)?.code === "ENOENT" ? map : null;
    }
    for (const line of content.split("\n")) {
      if (!line) continue;
      const record = parseRecord(line, day);
      if (record) map.set(record.key, record);
    }
    return map;
  }

  private load(day: string): Map<string, HistoryRecord> {
    const cached = this.days.get(day);
    if (cached && !this.unread.has(day)) return cached;
    const map = this.read(day);
    if (!map) {
      this.unread.add(day);
      const held = cached ?? new Map<string, HistoryRecord>();
      this.days.set(day, held);
      return held;
    }
    this.unread.delete(day);
    for (const [key, record] of cached ?? []) map.set(key, merge(map.get(key), record));
    this.days.set(day, map);
    return map;
  }

  upsert(record: HistoryRecord): boolean {
    const map = this.load(record.day);
    const old = map.get(record.key);
    const next = merge(old, record);
    if (old && old.updatedAt === next.updatedAt && old.phase === next.phase && old.title === next.title && old.cwd === next.cwd && old.model === next.model) return false;
    map.set(record.key, next);
    this.dirty.add(record.day);
    return true;
  }

  flush(): boolean {
    for (const day of [...this.dirty]) {
      const map = this.load(day);
      if (this.unread.has(day)) continue;
      const lines = [...map.values()].map((record) => {
        return JSON.stringify({
          key: record.key,
          provider: record.provider,
          sessionId: record.sessionId,
          title: record.title,
          cwd: record.cwd,
          phase: record.phase,
          model: record.model,
          remoteHost: record.remoteHost,
          firstSeen: record.firstSeen,
          updatedAt: record.updatedAt,
        });
      });
      try {
        replaceFile(join(this.dir, `${day}.jsonl`), `${lines.join("\n")}\n`, false);
        this.dirty.delete(day);
      } catch {
        continue;
      }
    }
    return this.dirty.size === 0;
  }

  scrubTitles(): boolean {
    let all = true;
    for (const day of this.listDays()) {
      const map = this.load(day);
      if (this.unread.has(day)) all = false;
      let changed = false;
      for (const [key, record] of map) {
        if (record.title === null) continue;
        map.set(key, { ...record, title: null });
        changed = true;
      }
      if (changed) this.dirty.add(day);
    }
    return this.flush() && all;
  }

  purge(retentionDays: number, now: number): void {
    const limit = retentionDays > 0 ? cutoffDay(now, retentionDays) : "9999-99-99";
    for (const day of this.listDays()) {
      if (day >= limit) continue;
      try {
        unlinkSync(join(this.dir, `${day}.jsonl`));
      } catch {
        continue;
      }
      this.forget(day);
    }
    for (const day of [...this.days.keys()]) {
      if (day < limit) this.forget(day);
    }
  }

  private forget(day: string): void {
    this.days.delete(day);
    this.dirty.delete(day);
    this.unread.delete(day);
  }

  trimCache(keepDay: string): void {
    for (const day of [...this.days.keys()]) {
      if (day !== keepDay && !this.dirty.has(day)) this.forget(day);
    }
  }

  readAll(): HistoryRecord[] {
    const out: HistoryRecord[] = [];
    for (const day of this.listDays().reverse()) {
      out.push(...this.load(day).values());
      if (out.length >= MAX_RECORDS) break;
    }
    this.trimCache(this.listDays().at(-1) ?? "");
    return out.sort((a, b) => b.updatedAt - a.updatedAt).slice(0, MAX_RECORDS);
  }
}
