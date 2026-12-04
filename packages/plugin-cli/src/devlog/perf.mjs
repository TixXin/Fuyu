export const PERF_WINDOW_MS = 5000;
const TAGS = { startup: "start", slow: "slow", lag: "lag" };
const WAIT_SHOWN_MS = 10;

function ms(value) {
  return `${Math.round((Number(value) || 0) * 10) / 10} ms`;
}

function times(count) {
  return count === 1 ? "once more" : `${count} more times`;
}

export function perfTag(record) {
  return TAGS[record.type] ?? "perf";
}

function startupText(record) {
  const parts = [`import ${ms(record.importMs)}`, ...(record.waitMs >= WAIT_SHOWN_MS ? [`waiting for services ${ms(record.waitMs)}`] : []), `apply ${ms(record.applyMs)}`];
  return `started in ${ms(record.ms)} (${parts.join(", ")})`;
}

function suspectsText(suspects) {
  return suspects.map((call) => `${call.plugin} ${call.label} ${ms(call.ms)}`).join(", ");
}

function lagText(record) {
  const suspects = Array.isArray(record.suspects) ? record.suspects : [];
  if (suspects.length > 0) return `event loop blocked ${ms(record.ms)}; slow at that moment: ${suspectsText(suspects)}`;
  return `event loop blocked ${ms(record.ms)}, not inside a timed callback (code after an await, a promise callback, a bare setTimeout or another plugin's loading): profile it with --inspect`;
}

export function perfBody(record) {
  const seconds = Math.round((record.windowMs ?? PERF_WINDOW_MS) / 1000);
  if (record.type === "slow" && record.repeated) return `${record.label} blocked ${times(record.repeated)} in the last ${seconds} s, up to ${ms(record.ms)}`;
  if (record.type === "lag" && record.repeated) return `event loop blocked ${times(record.repeated)} in the last ${seconds} s, up to ${ms(record.ms)}`;
  if (record.type === "startup") return startupText(record);
  if (record.type === "slow") return `${record.label}${record.where ? ` at ${record.where}` : ""} blocked the plugin host for ${ms(record.ms)}${record.thresholdMs ? ` (limit ${ms(record.thresholdMs)})` : ""}`;
  if (record.type === "lag") return lagText(record);
  return record.text ?? "";
}

function keyOf(record) {
  if (record.kind !== "perf" || (record.type !== "slow" && record.type !== "lag")) return null;
  return record.type === "slow" ? `slow\0${record.label}\0${record.where ?? ""}` : "lag";
}

export function throttlePerf(print, { windowMs = PERF_WINDOW_MS, timers = globalThis } = {}) {
  const groups = new Map();
  const later = (key) => {
    const timer = timers.setTimeout(() => flush(key), windowMs);
    timer?.unref?.();
    return timer;
  };
  const flush = (key) => {
    const group = groups.get(key);
    if (!group) return;
    if (group.count === 0) return void groups.delete(key);
    print({ ...group.last, ms: group.maxMs, repeated: group.count, windowMs });
    group.count = 0;
    group.maxMs = 0;
    group.timer = later(key);
  };
  return {
    push(record) {
      const key = keyOf(record);
      if (key === null) return print(record);
      const group = groups.get(key);
      if (!group) {
        print(record);
        groups.set(key, { count: 0, maxMs: 0, last: record, timer: later(key) });
        return;
      }
      group.count += 1;
      group.maxMs = Math.max(group.maxMs, Number(record.ms) || 0);
      group.last = record;
    },
    close() {
      for (const group of groups.values()) timers.clearTimeout(group.timer);
      groups.clear();
    },
  };
}
