import { join } from "node:path";
import { migrationStateGeneration, readMigrationState, writeMigrationState } from "./builtin-migration-files.mjs";
import { holdBuiltins } from "./builtin-migration-owner.mjs";
import { readYamlMigrationInfo, writeEntryDisabled } from "./builtin-migration-yml.mjs";
import { SOURCE } from "./sources-key.mjs";

export const MIGRATION_WATCHDOG_MS = 60_000;

export class BuiltinMigrationWatchdog {
  constructor({
    dir,
    config = "plugins.yml",
    specs,
    normalizeSpecs,
    clock = globalThis,
    now = null,
    watchdogMs = MIGRATION_WATCHDOG_MS,
    services,
    getEntry,
    reapply,
    onSync = null,
    onError = null,
  }) {
    this.dir = dir;
    this.ymlFile = join(dir, config);
    this.specs = typeof normalizeSpecs === "function" ? normalizeSpecs(specs) : (specs ?? {});
    this.clock = clock;
    this.now = typeof now === "function" ? now : typeof clock?.now === "function" ? () => clock.now() : Date.now;
    this.watchdogMs = watchdogMs;
    this.services = services;
    this.getEntry = getEntry;
    this.reapply = reapply;
    this.onSync = onSync;
    this.onError = onError;
    this.timers = new Map();
    this.rollingBack = new Set();
    this.pendingTasks = new Set();
    this.cached = null;
    this.cachedGeneration = -1;
    this.disposed = false;
  }

  get stage2Specs() {
    return Object.values(this.specs).filter((spec) => spec.stage === 2);
  }

  state({ fresh = false } = {}) {
    const generation = migrationStateGeneration(this.dir);
    if (fresh || !this.cached || generation !== this.cachedGeneration) {
      this.cached = readMigrationState(this.dir);
      this.cachedGeneration = generation;
    }
    return this.cached;
  }

  save(state) {
    const saved = writeMigrationState(this.dir, state);
    this.cached = { version: saved.version, entries: saved.entries };
    this.cachedGeneration = migrationStateGeneration(this.dir);
    return saved;
  }

  async settle() {
    while (this.pendingTasks.size > 0) {
      await Promise.all([...this.pendingTasks]);
    }
  }

  install(ctx) {
    const targets = new Set(this.stage2Specs.map((spec) => spec.target));
    if (targets.size === 0) return () => {};
    const checkAll = () => this.evaluate();
    const offService = this.services.watch(checkAll);
    const offInit = ctx.on("loader/entry-init", (entry) => {
      if (targets.has(entry?.options?.id)) this.state({ fresh: true });
      this.evaluate();
    });
    const offStatus = ctx.on("internal/status", checkAll);
    const offFault = ctx.on("plugin-base/fault", (pluginId, error) => {
      for (const spec of this.stage2Specs) {
        if (spec.target !== pluginId) continue;
        const rec = this.state().entries[spec.oldId];
        if (rec?.activeOwner === spec.target && rec?.phase !== "stage2-active") {
          void this.rollback(spec, String(error?.message ?? error ?? "startup fault"));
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
    const state = this.state({ fresh: true });
    for (const spec of this.stage2Specs) {
      if (state.entries[spec.oldId]?.activeOwner === spec.target) this.arm(spec);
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
    const state = this.state();
    const entries = { ...state.entries };
    let dirty = false;
    for (const spec of this.stage2Specs) {
      const rec = entries[spec.oldId];
      if (rec?.activeOwner !== spec.target || this.rollingBack.has(spec.oldId)) continue;
      const rejected = this.getEntry(spec.target)?.options?.[SOURCE]?.rejected;
      if (rejected) {
        void this.rollback(spec, rejected.reason ?? `${spec.target} manifest rejected`);
        continue;
      }
      if (this.isSatisfied(spec)) {
        this.disarm(spec.oldId);
        if (rec.phase !== "stage2-active") {
          entries[spec.oldId] = { ...rec, phase: "stage2-active", rollback: null, updatedAt: this.now() };
          dirty = true;
        }
      } else {
        this.arm(spec);
      }
    }
    if (!dirty) return;
    try {
      this.onSync?.(this.save({ ...state, entries }));
    } catch (error) {
      this.onError?.(error);
    }
  }

  moveSwitchBack(spec) {
    try {
      const info = readYamlMigrationInfo(this.ymlFile, spec.oldId, spec.target);
      if (info.intact && info.target) writeEntryDisabled(this.ymlFile, spec.oldId, info.target.disabled === true);
      return null;
    } catch (error) {
      return String(error?.message ?? error);
    }
  }

  rollback(spec, reason) {
    if (this.disposed || this.rollingBack.has(spec.oldId)) return Promise.resolve();
    this.rollingBack.add(spec.oldId);
    this.disarm(spec.oldId);
    const task = (async () => {
      try {
        const state = this.state({ fresh: true });
        const rec = state.entries[spec.oldId] ?? { target: spec.target, stage: spec.stage };
        const switchMoveError = rec.activeOwner === spec.target ? this.moveSwitchBack(spec) : null;
        const next = this.save({
          ...state,
          entries: {
            ...state.entries,
            [spec.oldId]: {
              ...rec,
              phase: "rolled-back",
              activeOwner: spec.oldId,
              builtinRetired: false,
              dataAuthority: spec.oldId,
              switchMoveError,
              rollback: { reason, packageVersion: rec.installedVersion ?? "unknown", at: this.now() },
              updatedAt: this.now(),
            },
          },
        });
        this.onSync?.(next);
      } catch (error) {
        holdBuiltins(this.dir, [spec.oldId], `rollback could not be saved: ${error?.message ?? error}`);
        this.onError?.(error);
      } finally {
        this.rollingBack.delete(spec.oldId);
      }
      await this.reapply();
    })();
    this.pendingTasks.add(task);
    return task.finally(() => this.pendingTasks.delete(task));
  }
}
