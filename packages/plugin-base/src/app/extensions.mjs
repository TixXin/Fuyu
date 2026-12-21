import { validateExtensionValue } from "@fuyu/plugin-manifest";
import { PEER_WINDOW } from "../protocol.mjs";
import { installInjectableAccessor } from "../host/owner.mjs";
import { serviceError } from "../host/services.mjs";
import { SOURCE } from "../host/sources.mjs";
import {
  BUILTIN_SEAM_POINTS, BUILTIN_SEAM_SERVICES, EXTENSIONS_BRIDGE_DEF, EXTENSIONS_BRIDGE_NAME, REMOTE_CALLBACK_PREFIX,
  activeBuiltinSeamsFrom, assertPointName, buildPointDef, buildRemoteSpec, callerInfo, canOwnPoint, createPointHandle, findRemoteDefIn,
  isObject, normalizeContributionInput, normalizePointServices, recordsFingerprint, remoteCallerInfo, resolveRecords,
  sanitizeRemotePayload, scanManifestExtensions, summarizeExtensionPoint, toPublicEntry,
} from "./extensionsHelpers.mjs";

export { BUILTIN_SEAM_POINTS, BUILTIN_SEAM_SERVICES, EXTENSIONS_BRIDGE_DEF, EXTENSIONS_BRIDGE_NAME, REMOTE_CALLBACK_PREFIX };

export class PluginExtensions {
  constructor({ services = null, usage = null, activation = null } = {}) {
    Object.assign(this, { services, usage, activation, ctx: null, bridgeHandle: null, seq: 0 });
    this.definitions = new Map();
    this.yielded = new Map();
    this.runtime = new Map();
    this.declaredPoints = new Map();
    this.declarative = new Map();
    this.warnedInvalid = new Set();
    this.seamWatchers = new Set();
  }

  activeBuiltinSeams() { return activeBuiltinSeamsFrom(this.definitions); }
  watchSeams(listener) { this.seamWatchers.add(listener); return () => this.seamWatchers.delete(listener); }
  notifySeams() { for (const fn of this.seamWatchers) fn(); }

  install(ctx) {
    this.ctx = ctx;
    const hub = this;
    const unaccess = installInjectableAccessor(ctx, "extensions", function () {
      const caller = this;
      return Object.freeze({
        define: (pointName, spec) => hub.define(caller, pointName, spec),
        consume: (pointName, spec) => hub.consume(caller, pointName, spec),
        contribute: (pointName, entry) => hub.contribute(caller, pointName, entry),
        list: (pointName) => hub.list(pointName),
      });
    });
    if (this.services) {
      this.bridgeHandle = this.services.provideBuiltin(ctx, EXTENSIONS_BRIDGE_DEF, {
        contribute: (params, caller) => this.contributeRemote(params, caller),
        withdraw: (params, caller) => this.withdrawRemote(params, caller),
        list: (params) => this.list(params?.point ?? undefined),
        define: (params, caller) => this.defineRemote(params, caller),
        undefine: (params, caller) => this.undefineRemote(params, caller),
        invoke: (params, caller) => this.invokeRemote(params, caller),
      });
    }
    const refresh = () => this.refreshDeclarative();
    const disposers = [
      ctx.on("loader/entry-init", refresh),
      ctx.on("loader/partial-dispose", refresh),
      ctx.on("internal/status", refresh),
      ctx.on("plugin-base/gate", refresh),
      ctx.on("plugin-base/peer-gone", () => this.dropRemote((r) => r.fromPeer === true)),
      ctx.on("plugin-base/peer-state", (statuses) => this.syncRemoteStatuses(statuses)),
      ctx.on("plugin-base/remote-plugin-gone", (plugin) => this.dropPluginRemote(plugin)),
    ];
    const offDispose = ctx.effect(() => () => this.clearAll(), "ctx.extensions");
    refresh();
    return () => {
      disposers.forEach((off) => off());
      void offDispose();
      void unaccess();
      void this.bridgeHandle?.dispose();
    };
  }

  clearAll() {
    for (const map of [this.definitions, this.yielded, this.runtime, this.declaredPoints, this.declarative, this.warnedInvalid]) map.clear();
    this.notifySeams();
  }

  refreshDeclarative() {
    const prevPoints = new Set(this.declarative.keys());
    const prevSnapshots = new Map();
    for (const pointName of this.definitions.keys()) prevSnapshots.set(pointName, recordsFingerprint(this.resolvedRecords(pointName)));
    const { declaredPoints, declarativeByPoint } = scanManifestExtensions(this.ctx);
    this.declaredPoints = declaredPoints;
    this.declarative = declarativeByPoint;
    for (const pointName of new Set([...prevPoints, ...declarativeByPoint.keys()])) {
      if (!this.definitions.has(pointName)) continue;
      if (recordsFingerprint(this.resolvedRecords(pointName)) !== prevSnapshots.get(pointName)) this.notify(pointName);
    }
  }

  consume(caller, pointName, spec = {}) {
    if (spec !== undefined && !isObject(spec)) throw serviceError("bad-params", `ctx.extensions.consume(${pointName}): spec must be an object`);
    return this.define(caller, pointName, { allowHandoff: true, ...spec });
  }

  applyPointDefinition(pointName, def, info, auth) {
    const existing = this.definitions.get(pointName) ?? null;
    if (existing) {
      if (existing.replacing && info.isBuiltin) {
        this.pushYielded(pointName, def);
        this.fireHandoff(def, { active: false, owner: existing.owner, point: pointName });
      } else if (existing.allowHandoff && (auth.replacing || info.isBuiltin || existing.owner === info.plugin)) {
        this.pushYielded(pointName, existing);
        this.definitions.set(pointName, def);
        this.fireHandoff(existing, { active: false, owner: def.owner, point: pointName });
        this.fireHandoff(def, { active: true, owner: def.owner, point: pointName });
      } else {
        throw serviceError("already-defined", `extension point "${pointName}" is already defined by ${existing.owner}`, { point: pointName, owner: existing.owner });
      }
    } else {
      this.definitions.set(pointName, def);
    }
    this.notifySeams();
  }

  define(caller, pointName, spec = {}) {
    assertPointName(pointName, "ctx.extensions.define");
    if (spec !== undefined && !isObject(spec)) throw serviceError("bad-params", `ctx.extensions.define(${pointName}): spec must be an object`);
    const info = callerInfo(caller, this.services?.essential);
    const existing = this.definitions.get(pointName) ?? null;
    const services = normalizePointServices(pointName, spec, existing);
    const auth = canOwnPoint(info, pointName, existing, services);
    if (!auth.allowed) {
      throw serviceError("extension-point-scope", `${info.plugin} cannot define extension point "${pointName}": third-party points must match <scope>.<point>/v<N> or be covered by fuyu.replaces`, { point: pointName, plugin: info.plugin });
    }
    const declaredSpec = info.declared?.extensionPoints?.[pointName] ?? this.declaredPoints.get(pointName) ?? null;
    const def = buildPointDef(caller, info, pointName, spec, existing, declaredSpec, auth, services);
    this.applyPointDefinition(pointName, def, info, auth);
    const unregister = caller.effect(() => () => this.undefine(pointName, def), `ctx.extensions.define(${pointName})`);
    return createPointHandle(this, caller, pointName, def, unregister);
  }

  defineRemote(params, caller) {
    const plugin = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
    if (!plugin || caller?.window === PEER_WINDOW) throw serviceError("forbidden", "remote extension point definition requires a non-restricted plugin caller");
    const pointName = params?.point;
    assertPointName(pointName, "extensions.bridge.define");
    const info = remoteCallerInfo(this.ctx, plugin, this.services?.essential);
    const cur = this.definitions.get(pointName) ?? null;
    if (cur?.remote && cur.owner === plugin) this.undefine(pointName, cur);
    const existing = this.definitions.get(pointName) ?? null;
    const spec = buildRemoteSpec(params);
    const services = normalizePointServices(pointName, spec, existing);
    const auth = canOwnPoint(info, pointName, existing, services);
    if (!auth.allowed) {
      throw serviceError("extension-point-scope", `${plugin} cannot define extension point "${pointName}": third-party points must match <scope>.<point>/v<N> or be covered by fuyu.replaces`, { point: pointName, plugin });
    }
    const declaredSpec = info.declared?.extensionPoints?.[pointName] ?? this.declaredPoints.get(pointName) ?? null;
    const def = { ...buildPointDef(this.ctx, info, pointName, spec, existing, declaredSpec, auth, services), remote: true };
    this.applyPointDefinition(pointName, def, info, auth);
    return this.remoteSnapshot(pointName, def);
  }

  undefineRemote(params, caller) {
    const plugin = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
    const def = plugin && typeof params?.point === "string" ? findRemoteDefIn(this.definitions, this.yielded, params.point, plugin) : null;
    if (!def) return { removed: false };
    this.undefine(params.point, def);
    return { removed: true };
  }

  invokeRemote(params, caller) {
    const plugin = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
    const pointName = params?.point;
    assertPointName(pointName, "extensions.bridge.invoke");
    const def = (plugin && findRemoteDefIn(this.definitions, this.yielded, pointName, plugin)) ?? this.definitions.get(pointName) ?? null;
    if (!def || (plugin && def.owner !== plugin)) throw serviceError("forbidden", `${String(plugin)} does not own extension point "${pointName}"`, { point: pointName });
    return this.invoke(pointName, def, params?.entryId, params?.payload);
  }

  remoteSnapshot(pointName, def = this.definitions.get(pointName) ?? null) {
    const activeDef = this.definitions.get(pointName) ?? null;
    const records = this.resolvedRecords(pointName, def ?? activeDef);
    return {
      point: pointName, owner: activeDef?.owner ?? null, active: Boolean(def && !def.disposed && activeDef === def),
      entries: records.map((r) => toPublicEntry(r)), invocableKeys: records.filter((r) => r.handler || r.command).map((r) => r.key),
    };
  }

  pushYielded(pointName, def) {
    let stack = this.yielded.get(pointName);
    if (!stack) this.yielded.set(pointName, (stack = []));
    stack.push(def);
  }

  undefine(pointName, def) {
    if (def.disposed) return;
    def.disposed = true;
    def.listeners.clear();
    const stack = this.yielded.get(pointName);
    if (this.definitions.get(pointName) !== def) {
      if (stack) {
        const idx = stack.indexOf(def);
        if (idx >= 0) stack.splice(idx, 1);
        if (stack.length === 0) this.yielded.delete(pointName);
      }
      return;
    }
    this.definitions.delete(pointName);
    if (stack) {
      while (stack.length > 0) {
        const next = stack.pop();
        if (!next.disposed) {
          this.definitions.set(pointName, next);
          if (stack.length === 0) this.yielded.delete(pointName);
          this.fireHandoff(next, { active: true, owner: next.owner, point: pointName });
          this.notify(pointName);
          this.notifySeams();
          return;
        }
      }
      this.yielded.delete(pointName);
    }
    this.notifySeams();
  }

  fireHandoff(def, event) {
    if (def.disposed) return;
    if (def.remote) this.bridgeHandle?.emit("handoff", { point: def.point, targetPlugin: def.owner, event });
    if (!def.onHandoff) return;
    try {
      def.onHandoff(event);
    } catch (error) {
      def.ctx?.logger?.("extensions")?.warn?.(error);
    }
  }

  contribute(caller, pointName, input) {
    assertPointName(pointName, "ctx.extensions.contribute");
    const info = callerInfo(caller);
    const normalized = normalizeContributionInput(pointName, input, info.declared, false);
    const key = `${info.plugin}:${normalized.id}`;
    this.validateAgainstSchema(pointName, normalized.id, normalized.data);
    if (this.runtime.get(pointName)?.has(key)) {
      throw serviceError("duplicate", `contribution "${normalized.id}" for "${pointName}" is already registered by ${info.plugin}`, { point: pointName, id: normalized.id, plugin: info.plugin });
    }
    const handler = normalized.handler && this.usage ? this.usage.wrap(info.plugin, normalized.handler, `extension ${pointName}#${normalized.id}`) : normalized.handler;
    const record = { key, id: normalized.id, plugin: info.plugin, kind: "runtime", data: normalized.data, order: normalized.order, command: normalized.command, handler, remote: false, seq: ++this.seq };
    let removed = false;
    let bucket = null;
    const remove = () => {
      if (removed) return;
      removed = true;
      if (bucket?.get(key) === record) bucket.delete(key);
      if (bucket && bucket.size === 0 && this.runtime.get(pointName) === bucket) this.runtime.delete(pointName);
      this.notify(pointName);
    };
    const stopEffect = caller.effect(() => {
      bucket = this.runtime.get(pointName);
      if (!bucket) this.runtime.set(pointName, (bucket = new Map()));
      bucket.set(key, record);
      this.notify(pointName);
      return remove;
    }, `ctx.extensions.contribute(${pointName}:${normalized.id})`);
    return () => {
      remove();
      return stopEffect();
    };
  }

  contributeRemote(params, caller) {
    const plugin = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
    if (!plugin) throw serviceError("forbidden", "remote extension contribution requires a plugin caller");
    const pointName = params?.point;
    assertPointName(pointName, "extensions.bridge.contribute");
    const entry = [...(this.ctx?.loader?.entries?.() ?? [])].find((item) => item.options?.id === plugin) ?? null;
    const declared = entry?.options?.[SOURCE]?.declared ?? null;
    const normalized = normalizeContributionInput(pointName, { id: params?.id, data: params?.data, command: params?.command, order: params?.order }, declared, true);
    const key = `${plugin}:${normalized.id}`;
    this.validateAgainstSchema(pointName, normalized.id, normalized.data);
    let bucket = this.runtime.get(pointName);
    if (!bucket) this.runtime.set(pointName, (bucket = new Map()));
    bucket.set(key, { key, id: normalized.id, plugin, kind: "runtime", data: normalized.data, order: normalized.order, command: normalized.command, handler: null, remote: true, fromPeer: caller?.window === PEER_WINDOW, seq: ++this.seq });
    this.notify(pointName);
    return { ok: true, key };
  }

  withdrawRemote(params, caller) {
    const plugin = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
    if (!plugin) throw serviceError("forbidden", "remote extension withdraw requires a plugin caller");
    const pointName = params?.point;
    const id = params?.id;
    if (typeof pointName !== "string" || typeof id !== "string") return { removed: false };
    const bucket = this.runtime.get(pointName);
    const key = `${plugin}:${id}`;
    if (!bucket?.get(key)?.remote) return { removed: false };
    bucket.delete(key);
    if (bucket.size === 0) this.runtime.delete(pointName);
    this.notify(pointName);
    return { removed: true };
  }

  dropRemote(predicate = () => true) {
    const touched = new Set();
    for (const [pointName, bucket] of this.runtime.entries()) {
      for (const [key, record] of bucket.entries()) {
        if (record.remote && predicate(record)) { bucket.delete(key); touched.add(pointName); }
      }
      if (bucket.size === 0) this.runtime.delete(pointName);
    }
    for (const pointName of touched) this.notify(pointName);
  }

  dropPluginRemote(plugin) {
    if (typeof plugin !== "string" || !plugin) return;
    this.dropRemote((record) => record.plugin === plugin);
    for (const pointName of new Set([...this.definitions.keys(), ...this.yielded.keys()])) {
      let def;
      while ((def = findRemoteDefIn(this.definitions, this.yielded, pointName, plugin))) this.undefine(pointName, def);
    }
  }

  syncRemoteStatuses(statuses) {
    if (statuses instanceof Map) this.dropRemote((record) => record.fromPeer === true && statuses.get(record.plugin)?.state !== "running");
  }

  validateAgainstSchema(pointName, id, data) {
    const schema = this.definitions.get(pointName)?.schema ?? this.declaredPoints.get(pointName)?.schema ?? null;
    if (!schema) return;
    const res = validateExtensionValue(schema, data);
    if (!res.ok) throw serviceError("bad-contribution", `contribution "${id}" for "${pointName}" failed schema validation: ${res.errors.map((err) => err.message).join("; ")}`, { point: pointName, id, errors: res.errors });
  }

  resolvedRecords(pointName, def = this.definitions.get(pointName) ?? null) {
    const schema = def?.schema ?? this.declaredPoints.get(pointName)?.schema ?? null;
    const multiple = def ? def.multiple : (this.declaredPoints.get(pointName)?.multiple ?? true);
    return resolveRecords(pointName, {
      runtimeBucket: this.runtime.get(pointName),
      declBucket: this.declarative.get(pointName),
      schema,
      multiple,
      onInvalid: (record, errors) => {
        const warnKey = `${pointName}\0${record.key}\0${record.kind}`;
        if (this.warnedInvalid.has(warnKey)) return;
        this.warnedInvalid.add(warnKey);
        this.ctx?.logger?.("extensions")?.warn?.("ignoring invalid %s contribution %s for %s: %s", record.kind, record.key, pointName, errors.map((err) => err.message).join("; "));
      },
    });
  }

  entriesForHandle(pointName, def) {
    return this.resolvedRecords(pointName, def).map((record) => toPublicEntry(record, (key, payload) => this.invoke(pointName, def, key, payload)));
  }

  notify(pointName) {
    const def = this.definitions.get(pointName);
    if (!def || def.disposed) return;
    if (def.remote) this.bridgeHandle?.emit("changed", this.remoteSnapshot(pointName, def));
    if (def.listeners.size === 0) return;
    const entries = this.entriesForHandle(pointName, def);
    for (const listener of [...def.listeners]) {
      try {
        listener(entries);
      } catch (error) {
        def.ctx?.logger?.("extensions")?.warn?.(error);
      }
    }
  }

  async invoke(pointName, def, entryId, payload) {
    if (typeof entryId !== "string" || entryId.trim() === "") {
      throw serviceError("bad-params", `extension point "${pointName}" invoke requires a contribution id`);
    }
    const records = this.resolvedRecords(pointName, def);
    const record = records.find((item) => item.key === entryId) ?? records.find((item) => item.id === entryId);
    if (!record) throw serviceError("not-found", `contribution "${entryId}" was not found on extension point "${pointName}"`, { point: pointName, id: entryId });
    if (record.handler) return await record.handler(payload, Object.freeze({ point: pointName, id: record.id, plugin: record.plugin, caller: def.owner }));
    if (!record.command) throw serviceError("not-invocable", `contribution "${record.id}" on "${pointName}" has neither a runtime handler nor a bound command`, { point: pointName, id: record.id });
    await this.wakeContributor(pointName, record);
    const updated = this.runtime.get(pointName)?.get(record.key);
    if (updated?.handler) return await updated.handler(payload, Object.freeze({ point: pointName, id: updated.id, plugin: updated.plugin, caller: def.owner }));
    if (!this.services) throw serviceError("not-ready", "commands/v1 service is not available to invoke extension contribution");
    const args = record.command.startsWith(REMOTE_CALLBACK_PREFIX) ? { __fuyuExtInvoke: true, payload: sanitizeRemotePayload(payload) ?? null, caller: def.owner } : payload;
    return await this.services.invoke("commands/v1", "run", { plugin: record.plugin, command: record.command, args }, { plugin: def.owner });
  }

  async wakeContributor(pointName, record) {
    if (!this.activation) return;
    await this.activation.forExtends(pointName);
    const entry = this.activation.entryOf(record.plugin);
    if (!entry || !this.activation.dormant(entry)) return;
    const byCommand = this.activation.forCommand(record.plugin, record.command);
    if (byCommand) return void (await byCommand);
    await this.activation.activate(record.plugin, `extends:${pointName}`);
  }

  list(pointName) {
    if (pointName !== undefined) {
      assertPointName(pointName, "ctx.extensions.list");
      return this.resolvedRecords(pointName).map((record) => toPublicEntry(record));
    }
    const names = new Set([...this.definitions.keys(), ...this.declaredPoints.keys(), ...this.runtime.keys(), ...this.declarative.keys()]);
    return [...names].sort().map((name) => {
      const def = this.definitions.get(name) ?? null;
      return summarizeExtensionPoint(name, def, this.declaredPoints.get(name) ?? null, this.resolvedRecords(name, def).map((r) => toPublicEntry(r)));
    });
  }
}
