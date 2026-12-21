import { readMigrationState, writeMigrationState } from "./builtin-migration-files.mjs";
import { SOURCE } from "./sources-key.mjs";

export const MIGRATION_WATCHDOG_MS = 60_000;

export class BuiltinMigrationWatchdog {
  constructor({
    dir,
    specs,
    normalizeSpecs,
    clock = globalThis,
    now = null,
    watchdogMs = MIGRATION_WATCHDOG_MS,
    services,
    getEntry,
    reapply,
    onSync = null,
  }) {
    this.dir = dir;
    this.specs = typeof normalizeSpecs === "function" ? normalizeSpecs(specs) : (specs ?? {});
    this.clock = clock;
    this.now = typeof now === "function" ? now : typeof clock?.now === "function" ? () => clock.now() : Date.now;
    this.watchdogMs = watchdogMs;
    this.services = services;
    this.getEntry = getEntry;
    this.reapply = reapply;
    this.onSync = onSync;
    this.timers = new Map();
    this.rollingBack = new Set();
    this.pendingTasks = new Set();
    this.disposed = false;
  }

  async settle() {
    while (this.pendingTasks.size > 0) {
      await Promise.all([...this.pendingTasks]);
    }
  }

  install(ctx) {
    const checkAll = () => this.evaluate();
    const offService = this.services.watch(checkAll);
    const offInit = ctx.on("loader/entry-init", checkAll);
    const offStatus = ctx.on("internal/status", checkAll);
    const offFault = ctx.on("plugin-base/fault", (pluginId, error) => {
      for (const spec of Object.values(this.specs)) {
        if (spec.stage === 2 && spec.target === pluginId) {
          const state = readMigrationState(this.dir);
          if (state.entries[spec.oldId]?.activeOwner === spec.target && state.entries[spec.oldId]?.phase !== "stage2-active") {
            void this.rollback(spec, String(error?.message ?? error ?? "startup fault"));
          }
        }
      }
    });
    this.armNeeded();
    return () => {
      this.disposed = true;
      offService();
      offInit();
      offStatus();
      offFault();
      for (const timer of this.timers.values()) this.clock.clearTimeout(timer);
      this.timers.clear();
    };
  }

  armNeeded() {
    if (this.disposed) return;
    const state = readMigrationState(this.dir);
    for (const spec of Object.values(this.specs)) {
      if (spec.stage !== 2) continue;
      const rec = state.entries[spec.oldId];
      if (rec?.activeOwner !== spec.target) continue;
      this.arm(spec);
    }
    this.evaluate();
  }

  arm(spec) {
    if (this.timers.has(spec.oldId) || this.disposed) return;
    const timer = this.clock.setTimeout(() => {
      this.timers.delete(spec.oldId);
      if (this.disposed || this.isSatisfied(spec)) return;
      const missing = this.missingServices(spec);
      const reason = missing.length > 0
        ? `startup watchdog timeout (${this.watchdogMs}ms): ${spec.target} did not provide ${missing.join(", ")}`
        : `startup watchdog timeout (${this.watchdogMs}ms): ${spec.target} did not reach running state`;
      void this.rollback(spec, reason);
    }, this.watchdogMs);
    timer?.unref?.();
    this.timers.set(spec.oldId, timer);
  }

  disarm(oldId) {
    const timer = this.timers.get(oldId);
    if (timer !== undefined) {
      this.clock.clearTimeout(timer);
      this.timers.delete(oldId);
    }
  }

  missingServices(spec) {
    const provided = this.services.list();
    return spec.requiredServices.filter(
      (svc) => !provided.some((item) => item.name === svc && item.plugin === spec.target),
    );
  }

  isSatisfied(spec) {
    const entry = this.getEntry(spec.target);
    if (!entry) return false;
    if (entry.options?.disabled === true) return true;
    if (entry.options?.[SOURCE]?.rejected) return false;
    if (entry.innerFiber && entry.innerFiber.state !== 2) return false;
    return this.missingServices(spec).length === 0;
  }

  evaluate() {
    if (this.disposed) return;
    const state = readMigrationState(this.dir);
    let dirty = false;
    for (const spec of Object.values(this.specs)) {
      if (spec.stage !== 2) continue;
      const rec = state.entries[spec.oldId];
      if (rec?.activeOwner !== spec.target || this.rollingBack.has(spec.oldId)) continue;
      const entry = this.getEntry(spec.target);
      const rejected = entry?.options?.[SOURCE]?.rejected;
      if (rejected) {
        void this.rollback(spec, rejected.reason ?? `${spec.target} manifest rejected`);
        continue;
      }
      if (this.isSatisfied(spec)) {
        this.disarm(spec.oldId);
        if (rec.phase !== "stage2-active") {
          state.entries[spec.oldId] = { ...rec, phase: "stage2-active", rollback: null, updatedAt: this.now() };
          dirty = true;
        }
      } else {
        this.arm(spec);
      }
    }
    if (dirty) {
      const saved = writeMigrationState(this.dir, state);
      this.onSync?.(saved);
    }
  }

  rollback(spec, reason) {
    if (this.disposed || this.rollingBack.has(spec.oldId)) return Promise.resolve();
    this.rollingBack.add(spec.oldId);
    this.disarm(spec.oldId);
    const task = (async () => {
      try {
        const state = readMigrationState(this.dir);
        const rec = state.entries[spec.oldId] ?? { target: spec.target, stage: spec.stage };
        const next = writeMigrationState(this.dir, {
          ...state,
          entries: {
            ...state.entries,
            [spec.oldId]: {
              ...rec,
              phase: "rolled-back",
              activeOwner: spec.oldId,
              builtinRetired: false,
              rollback: {
                reason,
                packageVersion: rec.installedVersion ?? "unknown",
                at: this.now(),
              },
              updatedAt: this.now(),
            },
          },
        });
        this.onSync?.(next);
        await this.reapply();
      } finally {
        this.rollingBack.delete(spec.oldId);
      }
    })();
    this.pendingTasks.add(task);
    return task.finally(() => this.pendingTasks.delete(task));
  }
}
