import { defineBuiltinSeam } from "../../../../../../packages/plugin-base/src/app/builtinSeam.mjs";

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

const adapterIdOf = (entry) => (typeof entry?.data?.id === "string" && entry.data.id ? entry.data.id : entry.id);

export function createExtensionControlRegistry(ctx, onChange) {
  let nextOrder = 1;

  const seam = defineBuiltinSeam(ctx, {
    point: "agents.controls/v1",
    legacySeam: "agents.controls",
    accessor: "agentControls",
    service: "agents.control/v1",
    registerAliases: ["registerAdapter"],
    onChange: (entries) => onChange?.(entries.length),
    toContribution: (spec, _caller, handle) => {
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
      const seq = nextOrder++;
      const id = spec.id === undefined ? `${spec.provider}:${seq}` : String(spec.id);
      if (!ADAPTER_ID_PATTERN.test(id)) {
        throw adapterError("bad-params", `control adapter id "${id}" contains invalid characters`);
      }
      if (handle.list().some((entry) => adapterIdOf(entry) === id)) {
        throw adapterError("conflict", `control adapter ${id} is already registered`, { id });
      }
      const effortOptions = normalizeEffortOptions(spec.effortOptions);
      return {
        id,
        order: -priority,
        data: {
          id,
          provider: spec.provider,
          priority,
          hasMatch: Boolean(spec.match),
          hasSwitchEffort: Boolean(spec.switchEffort),
          ...(effortOptions ? { effortOptions } : {}),
          needsUnlock: spec.needsUnlock !== false,
        },
        handler: async (payload) => {
          if (payload?.op === "match") return spec.match ? await spec.match(payload.session) : true;
          if (payload?.op === "switchEffort") return spec.switchEffort ? await spec.switchEffort(payload.params) : false;
          return spec.sendPrompt(payload?.params ?? payload);
        },
      };
    },
  });

  const adapterView = (entry) => {
    const id = adapterIdOf(entry);
    const provider = typeof entry.data?.provider === "string" ? entry.data.provider : "*";
    const priority = typeof entry.data?.priority === "number" && Number.isFinite(entry.data.priority) ? entry.data.priority : -(entry.order ?? 0);
    const effortOptions = normalizeEffortOptions(entry.data?.effortOptions);
    const hasSwitchEffort = entry.data?.hasSwitchEffort === true;
    return {
      id,
      plugin: typeof entry.plugin === "string" && entry.plugin ? entry.plugin : null,
      provider,
      priority,
      hasMatch: entry.data?.hasMatch === true,
      hasSwitchEffort,
      effortOptions,
      needsUnlock: entry.data?.needsUnlock !== false,
      switchEffort: hasSwitchEffort && entry.invoke ? (params) => entry.invoke({ op: "switchEffort", params }) : null,
      sendPrompt: (params) => entry.invoke({ op: "sendPrompt", params }),
      match: entry.data?.hasMatch === true && entry.invoke ? (session) => entry.invoke({ op: "match", session }) : null,
    };
  };

  return Object.freeze({
    register: (spec) => seam.register(spec),
    list() {
      return seam.list().map((entry) => {
        const view = adapterView(entry);
        return {
          id: view.id,
          provider: view.provider,
          priority: view.priority,
          canSwitchEffort: view.hasSwitchEffort || view.effortOptions !== undefined,
          ...(view.effortOptions ? { effortOptions: [...view.effortOptions] } : {}),
        };
      });
    },
    async matchAdapter(session, ownerAllowed) {
      for (const entry of seam.list()) {
        if (!entry.invoke) continue;
        const view = adapterView(entry);
        if (view.provider !== "*" && view.provider !== session.provider) continue;
        if (!view.plugin || typeof ownerAllowed !== "function" || !(await ownerAllowed(view.plugin))) continue;
        if (!view.match) {
          return {
            adapter: view,
            canSwitchEffort: view.hasSwitchEffort || view.effortOptions !== undefined,
            effortOptions: view.effortOptions ? [...view.effortOptions] : undefined,
            needsUnlock: view.needsUnlock,
          };
        }
        try {
          const outcome = await view.match(session);
          if (outcome === true) {
            return {
              adapter: view,
              canSwitchEffort: view.hasSwitchEffort || view.effortOptions !== undefined,
              effortOptions: view.effortOptions ? [...view.effortOptions] : undefined,
              needsUnlock: view.needsUnlock,
            };
          }
          if (isObject(outcome) && outcome.matched === true) {
            const effortOptions = normalizeEffortOptions(outcome.effortOptions) ?? (view.effortOptions ? [...view.effortOptions] : undefined);
            const canSwitchEffort = typeof outcome.canSwitchEffort === "boolean"
              ? outcome.canSwitchEffort
              : view.hasSwitchEffort || effortOptions !== undefined;
            const needsUnlock = typeof outcome.needsUnlock === "boolean" ? outcome.needsUnlock : view.needsUnlock;
            return { adapter: view, canSwitchEffort, effortOptions, needsUnlock };
          }
        } catch {}
      }
      return null;
    },
    subscribe: () => () => {},
    clear: () => {},
  });
}
