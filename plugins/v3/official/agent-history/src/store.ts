import { existsSync, mkdirSync, readdirSync, readFileSync, unlinkSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { MAX_RECORDS, cutoffDay, type HistoryRecord, type HistorySettings } from "./model.ts";

const SETTINGS_FILE = "config.json";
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

export function readSettingsFile(dir: string): unknown {
  try {
    return JSON.parse(readFileSync(join(dir, SETTINGS_FILE), "utf8"));
  } catch {
    return null;
  }
}

export function writeSettingsFile(dir: string, settings: HistorySettings): void {
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, SETTINGS_FILE), `${JSON.stringify(settings, null, 2)}\n`, "utf8");
}

export class HistoryStore {
  private readonly dir: string;
  private readonly days = new Map<string, Map<string, HistoryRecord>>();
  private readonly dirty = new Set<string>();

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

  private load(day: string): Map<string, HistoryRecord> {
    const cached = this.days.get(day);
    if (cached) return cached;
    const map = new Map<string, HistoryRecord>();
    const file = join(this.dir, `${day}.jsonl`);
    if (existsSync(file)) {
      try {
        for (const line of readFileSync(file, "utf8").split("\n")) {
          if (!line) continue;
          const record = parseRecord(line, day);
          if (record) map.set(record.key, record);
        }
      } catch {
        map.clear();
      }
    }
    this.days.set(day, map);
    return map;
  }

  upsert(record: HistoryRecord): boolean {
    const map = this.load(record.day);
    const old = map.get(record.key);
    const next = {
      ...record,
      title: record.title ?? old?.title ?? null,
      cwd: record.cwd ?? old?.cwd ?? null,
      model: record.model ?? old?.model ?? null,
      firstSeen: old ? old.firstSeen : record.firstSeen,
    };
    if (old && old.updatedAt === next.updatedAt && old.phase === next.phase && old.title === next.title && old.cwd === next.cwd && old.model === next.model) return false;
    map.set(record.key, next);
    this.dirty.add(record.day);
    return true;
  }

  flush(): void {
    if (this.dirty.size === 0) return;
    mkdirSync(this.dir, { recursive: true });
    for (const day of this.dirty) {
      const map = this.days.get(day);
      if (!map) continue;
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
      writeFileSync(join(this.dir, `${day}.jsonl`), `${lines.join("\n")}\n`, "utf8");
    }
    this.dirty.clear();
  }

  scrubTitles(): void {
    for (const day of this.listDays()) {
      const map = this.load(day);
      let changed = false;
      for (const [key, record] of map) {
        if (record.title === null) continue;
        map.set(key, { ...record, title: null });
        changed = true;
      }
      if (changed) this.dirty.add(day);
    }
    this.flush();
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
      this.days.delete(day);
      this.dirty.delete(day);
    }
    for (const day of [...this.days.keys()]) {
      if (day < limit) this.days.delete(day);
    }
  }

  trimCache(keepDay: string): void {
    for (const day of [...this.days.keys()]) {
      if (day !== keepDay && !this.dirty.has(day)) this.days.delete(day);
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
