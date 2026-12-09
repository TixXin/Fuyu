const PROVIDER_PATTERN = /^(\*|[a-zA-Z][a-zA-Z0-9._-]{0,62})$/;
const ADAPTER_ID_PATTERN = /^[a-zA-Z0-9][a-zA-Z0-9._:@/-]{0,127}$/;
const EFFORT_PATTERN = /^[a-zA-Z0-9][a-zA-Z0-9_-]{0,31}$/;

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

function adapterError(code, message, data) {
  return Object.assign(new Error(message), { code, ...(data ? { data } : {}) });
}

function normalizeEffortOptions(value) {
  if (!Array.isArray(value)) return undefined;
  const list = value.filter((item) => typeof item === "string" && EFFORT_PATTERN.test(item.trim())).map((item) => item.trim());
  return list.length > 0 ? list : undefined;
}

export function createControlAdapterRegistry() {
  const adapters = new Map();
  const listeners = new Set();
  let nextOrder = 1;

  function notify() {
    const count = adapters.size;
    for (const listener of [...listeners]) {
      try {
        listener(count);
      } catch {}
    }
  }

  function sortedAdapters() {
    return [...adapters.values()].sort((a, b) => (b.priority !== a.priority ? b.priority - a.priority : a.order - b.order));
  }

  return {
    register(spec) {
      if (!isObject(spec) || typeof spec.provider !== "string" || !PROVIDER_PATTERN.test(spec.provider)) {
        throw adapterError("bad-params", 'a control adapter needs a provider matching /^(\\*|[a-zA-Z][a-zA-Z0-9._-]{0,62})$/');
      }
      if (typeof spec.sendPrompt !== "function") {
        throw adapterError("bad-params", `control adapter for ${spec.provider} requires a sendPrompt function`);
      }
      if (spec.match !== undefined && typeof spec.match !== "function") {
        throw adapterError("bad-params", `control adapter for ${spec.provider}: match must be a function when given`);
      }
      if (spec.switchEffort !== undefined && typeof spec.switchEffort !== "function") {
        throw adapterError("bad-params", `control adapter for ${spec.provider}: switchEffort must be a function when given`);
      }
      const priority = spec.priority === undefined ? 0 : spec.priority;
      if (typeof priority !== "number" || !Number.isFinite(priority)) {
        throw adapterError("bad-params", `control adapter for ${spec.provider}: priority must be a finite number`);
      }
      const order = nextOrder++;
      const id = spec.id === undefined ? `${spec.provider}:${order}` : String(spec.id);
      if (!ADAPTER_ID_PATTERN.test(id)) {
        throw adapterError("bad-params", `control adapter id "${id}" contains invalid characters`);
      }
      if (adapters.has(id)) {
        throw adapterError("conflict", `control adapter ${id} is already registered`, { id });
      }
      const entry = {
        id,
        order,
        provider: spec.provider,
        priority,
        match: spec.match ?? null,
        sendPrompt: spec.sendPrompt,
        switchEffort: spec.switchEffort ?? null,
        effortOptions: normalizeEffortOptions(spec.effortOptions),
        needsUnlock: spec.needsUnlock !== false,
      };
      adapters.set(id, entry);
      notify();
      let active = true;
      return () => {
        if (!active) return;
        active = false;
        if (adapters.get(id) === entry) {
          adapters.delete(id);
          notify();
        }
      };
    },

    list() {
      return sortedAdapters().map((entry) => ({
        id: entry.id,
        provider: entry.provider,
        priority: entry.priority,
        canSwitchEffort: entry.switchEffort !== null || entry.effortOptions !== undefined,
        ...(entry.effortOptions ? { effortOptions: [...entry.effortOptions] } : {}),
      }));
    },

    async matchAdapter(session) {
      for (const entry of sortedAdapters()) {
        if (entry.provider !== "*" && entry.provider !== session.provider) continue;
        if (!entry.match) {
          return {
            adapter: entry,
            canSwitchEffort: entry.switchEffort !== null || entry.effortOptions !== undefined,
            effortOptions: entry.effortOptions ? [...entry.effortOptions] : undefined,
            needsUnlock: entry.needsUnlock,
          };
        }
        try {
          const outcome = await entry.match(session);
          if (outcome === true) {
            return {
              adapter: entry,
              canSwitchEffort: entry.switchEffort !== null || entry.effortOptions !== undefined,
              effortOptions: entry.effortOptions ? [...entry.effortOptions] : undefined,
              needsUnlock: entry.needsUnlock,
            };
          }
          if (isObject(outcome) && outcome.matched === true) {
            const effortOptions = normalizeEffortOptions(outcome.effortOptions) ?? (entry.effortOptions ? [...entry.effortOptions] : undefined);
            const canSwitchEffort = typeof outcome.canSwitchEffort === "boolean"
              ? outcome.canSwitchEffort
              : entry.switchEffort !== null || effortOptions !== undefined;
            const needsUnlock = typeof outcome.needsUnlock === "boolean" ? outcome.needsUnlock : entry.needsUnlock;
            return { adapter: entry, canSwitchEffort, effortOptions, needsUnlock };
          }
        } catch {}
      }
      return null;
    },

    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },

    clear() {
      if (adapters.size === 0) return;
      adapters.clear();
      notify();
    },
  };
}
