const CONTRIBUTION_ID = /^[A-Za-z0-9][A-Za-z0-9._:-]{0,63}$/;

export const BUILTIN_SEAM_SERVICES = Object.freeze({
  "translator.engines/v1": Object.freeze(["translator/v1"]),
  "lyrics.sources/v1": Object.freeze(["lyrics/v1"]),
  "calendar.sources/v1": Object.freeze(["calendar/v1"]),
  "agents.sources/v1": Object.freeze(["agents/v1"]),
  "agents.controls/v1": Object.freeze(["agents.control/v1"]),
  "clipboard.actions/v1": Object.freeze(["clipboard/v1", "clipboard.actions/v1"]),
  "screenshot.actions/v1": Object.freeze(["screenshot.actions/v1"]),
  "messages.sources/v1": Object.freeze(["messages/v1"]),
  "search.sources/v1": Object.freeze(["search/v1"]),
});

export function servicesForPoint(pointName) {
  return Object.hasOwn(BUILTIN_SEAM_SERVICES, pointName) ? BUILTIN_SEAM_SERVICES[pointName] : [];
}

function hashText(text) {
  let hash = 2166136261;
  for (let i = 0; i < text.length; i += 1) {
    hash ^= text.charCodeAt(i);
    hash = Math.imul(hash, 16777619);
  }
  return (hash >>> 0).toString(36);
}

export function safeContributionId(rawId, prefix = "item") {
  const text = String(rawId ?? "");
  if (CONTRIBUTION_ID.test(text)) return text;
  let cleaned = text.replace(/[^A-Za-z0-9._:-]/g, "_");
  if (!/^[A-Za-z0-9]/.test(cleaned)) cleaned = `${prefix}-${cleaned}`;
  const suffix = `-${hashText(text)}`;
  const maxBase = 64 - suffix.length;
  return `${cleaned.slice(0, Math.max(1, maxBase))}${suffix}`;
}

export function createFallbackExtensions() {
  const points = new Map();
  let seq = 0;

  const bucketOf = (pointName) => {
    let bucket = points.get(pointName);
    if (!bucket) points.set(pointName, (bucket = { records: new Map(), listeners: new Set() }));
    return bucket;
  };

  const toEntry = (pointName, record) =>
    Object.freeze({
      id: record.id,
      plugin: record.plugin,
      kind: "runtime",
      data: record.data,
      order: record.order,
      ...(record.handler ? { invoke: (payload) => Promise.resolve(record.handler(payload, { point: pointName, id: record.id, plugin: record.plugin, caller: "host" })) } : {}),
    });

  const sorted = (pointName) => {
    const bucket = points.get(pointName);
    if (!bucket) return [];
    return [...bucket.records.values()]
      .sort((a, b) => a.order - b.order || a.seq - b.seq || a.key.localeCompare(b.key))
      .map((record) => toEntry(pointName, record));
  };

  const notify = (pointName) => {
    const bucket = points.get(pointName);
    if (!bucket || bucket.listeners.size === 0) return;
    const entries = sorted(pointName);
    for (const listener of [...bucket.listeners]) {
      try {
        listener(entries);
      } catch {}
    }
  };

  return Object.freeze({
    define(pointName, spec = {}) {
      const bucket = bucketOf(pointName);
      if (typeof spec.onChange === "function") bucket.listeners.add(spec.onChange);
      let active = true;
      return Object.freeze({
        get point() {
          return pointName;
        },
        get owner() {
          return "host";
        },
        get active() {
          return active;
        },
        list: () => sorted(pointName),
        invoke: async (entryId, payload) => {
          const all = [...(points.get(pointName)?.records.values() ?? [])];
          const record = all.find((item) => item.key === entryId) ?? all.find((item) => item.id === entryId);
          if (!record?.handler) {
            throw Object.assign(new Error(`contribution "${entryId}" was not found on "${pointName}"`), { code: "not-found" });
          }
          return record.handler(payload, { point: pointName, id: record.id, plugin: record.plugin, caller: "host" });
        },
        onChange: (listener) => {
          bucket.listeners.add(listener);
          return () => {
            bucket.listeners.delete(listener);
            return Promise.resolve();
          };
        },
        dispose: () => {
          active = false;
          if (typeof spec.onChange === "function") bucket.listeners.delete(spec.onChange);
          return Promise.resolve();
        },
      });
    },
    consume(pointName, spec = {}) {
      return this.define(pointName, spec);
    },
    contribute(pointName, input) {
      const bucket = bucketOf(pointName);
      const id = safeContributionId(input.id);
      const key = `host:${id}`;
      const record = {
        key,
        id,
        plugin: "host",
        data: input.data,
        order: typeof input.order === "number" && Number.isFinite(input.order) ? input.order : 0,
        handler: typeof input.handler === "function" ? input.handler : null,
        seq: ++seq,
      };
      bucket.records.set(key, record);
      notify(pointName);
      let removed = false;
      return () => {
        if (removed) return;
        removed = true;
        if (bucket.records.get(key) === record) {
          bucket.records.delete(key);
          notify(pointName);
        }
      };
    },
    list(pointName) {
      return pointName === undefined ? [] : sorted(pointName);
    },
  });
}

export function defineBuiltinSeam(
  ctx,
  {
    point,
    legacySeam,
    accessor,
    service,
    services,
    onChange,
    onHandoff,
    toContribution,
    legacyMethods,
    replaceDuplicate = false,
    stackDuplicate = false,
    registerAliases = [],
  },
) {
  const ext = ctx?.extensions ?? createFallbackExtensions();
  const serviceList = Array.isArray(services) && services.length > 0
    ? services
    : typeof service === "string"
      ? [service]
      : servicesForPoint(point);

  const handle = ext.define(point, {
    allowHandoff: true,
    ...(serviceList[0] ? { service: serviceList[0] } : {}),
    ...(serviceList.length > 0 ? { services: serviceList } : {}),
    ...(onChange ? { onChange } : {}),
    ...(onHandoff ? { onHandoff } : {}),
  });

  const activeByLogicalId = new Map();
  let stackSeq = 0;

  function register(spec, caller = ctx) {
    const built = toContribution(spec, caller, handle);
    const logicalId = String(built.logicalId ?? built.id);
    if (replaceDuplicate) {
      const previous = activeByLogicalId.get(logicalId);
      if (previous) previous();
    }
    let contributionId = safeContributionId(built.id);
    if (stackDuplicate) {
      const used = new Set(handle.list().map((entry) => entry.id));
      while (used.has(contributionId)) {
        contributionId = safeContributionId(`${built.id}--${++stackSeq}`);
      }
    }
    const targetExt = caller?.extensions ?? ext;
    const rawDispose = targetExt.contribute(point, {
      id: contributionId,
      data: built.data,
      ...(built.order !== undefined ? { order: built.order } : {}),
      ...(built.handler ? { handler: built.handler } : {}),
    });
    let active = true;
    const off = () => {
      if (!active) return;
      active = false;
      if (replaceDuplicate && activeByLogicalId.get(logicalId) === off) activeByLogicalId.delete(logicalId);
      void rawDispose?.();
    };
    if (replaceDuplicate) activeByLogicalId.set(logicalId, off);
    return off;
  }

  const buildApi = (caller) => {
    const bind = (spec) => register(spec, caller);
    const api = { register: bind };
    for (const alias of registerAliases) api[alias] = bind;
    if (typeof legacyMethods === "function") Object.assign(api, legacyMethods(caller, handle));
    return Object.freeze(api);
  };

  if (accessor && ctx?.reflect?.accessor) {
    const stopAccessor = ctx.reflect.accessor(accessor, {
      get() {
        return buildApi(this);
      },
    });
    ctx.effect?.(() => stopAccessor, `${accessor}.accessor`);
  }

  if (legacySeam && typeof ctx?.provide === "function") {
    ctx.provide(legacySeam, buildApi(ctx));
  }

  return Object.freeze({
    handle,
    register,
    list: () => handle.list(),
    invoke: (entryId, payload) => handle.invoke(entryId, payload),
    dispose: () => handle.dispose(),
  });
}
