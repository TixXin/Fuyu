import { closeSync, existsSync, openSync, readFileSync, readSync, statSync } from "node:fs";
import { join } from "node:path";

export const DEV_LOG_DIR = "dev-logs";
export const DEV_LOG_HOST = "host.json";
const NEWLINE = 0x0a;

export function devLogFile(dataDir, id) {
  return join(dataDir, DEV_LOG_DIR, `${encodeURIComponent(id)}.jsonl`);
}

export function hostInfoFile(dataDir) {
  return join(dataDir, DEV_LOG_DIR, DEV_LOG_HOST);
}

function parse(lines) {
  return lines.flatMap((line) => {
    const text = line.replace(/\r$/, "");
    if (!text) return [];
    try {
      return [JSON.parse(text)];
    } catch {
      return [];
    }
  });
}

function linesOf(file) {
  return existsSync(file) ? readFileSync(file, "utf8").split("\n") : [];
}

export function readDevLog(file, { lines = 0 } = {}) {
  const records = parse([...linesOf(`${file}.old`), ...linesOf(file)]);
  return lines > 0 ? records.slice(-lines) : records;
}

function identity(file) {
  try {
    const stat = statSync(file);
    return { size: stat.size, id: `${stat.ino}:${stat.birthtimeMs}` };
  } catch {
    return null;
  }
}

export function followDevLog(file, onRecord, { pollMs = 250, fromStart = false, keepAlive = false } = {}) {
  const first = identity(file);
  let offset = first && !fromStart ? first.size : 0;
  let current = first?.id ?? null;
  let rest = Buffer.alloc(0);
  const tick = () => {
    const now = identity(file);
    if (!now) return;
    if (now.id !== current || now.size < offset) {
      current = now.id;
      offset = 0;
      rest = Buffer.alloc(0);
    }
    if (now.size === offset) return;
    const chunk = Buffer.alloc(now.size - offset);
    const fd = openSync(file, "r");
    try {
      readSync(fd, chunk, 0, chunk.length, offset);
    } finally {
      closeSync(fd);
    }
    offset = now.size;
    const buffer = Buffer.concat([rest, chunk]);
    const end = buffer.lastIndexOf(NEWLINE);
    if (end < 0) {
      rest = buffer;
      return;
    }
    rest = buffer.subarray(end + 1);
    for (const record of parse(buffer.subarray(0, end).toString("utf8").split("\n"))) onRecord(record);
  };
  const timer = setInterval(tick, pollMs);
  if (!keepAlive) timer.unref?.();
  return { tick, close: () => clearInterval(timer) };
}
