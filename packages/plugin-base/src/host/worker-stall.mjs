export const SPIN_CPU_RATIO = 0.6;
export const BLOCKED_HANG_FACTOR = 4;
export const BLOCKED_STRIKES = 3;
export const BLOCKED_WINDOW_MS = 600_000;
const LATE_CHECK_FACTOR = 2;
export const IDLE_HEARTBEAT_PACE = 4;

export const heartbeatPace = (policy) => (policy?.active === false ? IDLE_HEARTBEAT_PACE : 1);
const CPU_STIRRED_MS = 10;

export class WorkerStall {
  constructor({ heartbeatMs, hangTimeoutMs, blockedTimeoutMs = hangTimeoutMs * BLOCKED_HANG_FACTOR }) {
    Object.assign(this, { heartbeatMs, hangTimeoutMs, blockedTimeoutMs, beat: 0, checkedAt: 0 });
    this.clear();
  }

  retime({ heartbeatMs, hangTimeoutMs }) {
    if (hangTimeoutMs < this.hangTimeoutMs) this.clear();
    this.blockedTimeoutMs = (this.blockedTimeoutMs / this.hangTimeoutMs) * hangTimeoutMs;
    Object.assign(this, { heartbeatMs, hangTimeoutMs });
  }

  clear() {
    this.silentMs = 0;
    this.motionlessSince = 0;
    this.cpuAtStart = null;
    this.cpuAtMotion = null;
    this.burnedMs = 0;
  }

  reset(now, beat) {
    this.beat = beat;
    this.checkedAt = now;
    this.clear();
  }

  check(now, beat) {
    const gapMs = Math.max(0, now - this.checkedAt);
    const seenMs = Math.min(gapMs, LATE_CHECK_FACTOR * this.heartbeatMs);
    this.checkedAt = now;
    if (beat !== this.beat) {
      this.beat = beat;
      this.clear();
      return null;
    }
    this.silentMs += seenMs;
    if (gapMs > seenMs) this.motionlessSince += seenMs;
    if (this.silentMs >= this.hangTimeoutMs && this.burnedMs >= this.hangTimeoutMs * SPIN_CPU_RATIO) return "spin";
    if (this.silentMs - this.motionlessSince >= this.blockedTimeoutMs) return "blocked";
    return null;
  }

  wantsCpu() {
    return this.silentMs >= LATE_CHECK_FACTOR * this.heartbeatMs;
  }

  cpu(totalMs) {
    this.cpuAtStart ??= totalMs;
    this.cpuAtMotion ??= totalMs;
    this.burnedMs = totalMs - this.cpuAtStart;
    if (totalMs - this.cpuAtMotion < CPU_STIRRED_MS) return;
    this.cpuAtMotion = totalMs;
    this.motionlessSince = this.silentMs;
  }
}

const inMs = ({ user, system }) => (user + system) / 1000;

export function probeStall(slot) {
  if (slot.probing || !slot.stall.wantsCpu()) return;
  if (typeof slot.worker.cpuUsage !== "function") return slot.stall.cpu(inMs(process.cpuUsage()));
  const { beat } = slot.stall;
  slot.probing = true;
  slot.worker.cpuUsage().then(
    (usage) => {
      slot.probing = false;
      if (beat === slot.stall.beat) slot.stall.cpu(inMs(usage));
    },
    () => (slot.probing = false),
  );
}

export class BlockedStrikes {
  constructor({ limit = BLOCKED_STRIKES, windowMs = BLOCKED_WINDOW_MS } = {}) {
    Object.assign(this, { limit, windowMs, times: new Map() });
  }

  add(plugin, now = Date.now()) {
    const recent = (this.times.get(plugin) ?? []).filter((at) => now - at < this.windowMs);
    recent.push(now);
    this.times.set(plugin, recent);
    return recent.length >= this.limit;
  }

  forget(plugin) {
    this.times.delete(plugin);
  }
}
