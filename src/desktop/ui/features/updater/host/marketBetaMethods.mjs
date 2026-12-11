import { isObject, marketError, readState, writeState } from "./marketStore.mjs";

export function createBetaMethods({ dataDir, notify }) {
  return {
    setBeta: async (params) => {
      if (!isObject(params) || typeof params.name !== "string" || !params.name || typeof params.enabled !== "boolean") {
        throw marketError("bad-params", "setBeta expects { name: string, enabled: boolean }");
      }
      const state = readState(dataDir);
      const beta = { ...state.beta };
      if (params.enabled) beta[params.name] = true;
      else delete beta[params.name];
      writeState(dataDir, { ...state, beta });
      notify();
      return { name: params.name, enabled: params.enabled };
    },
  };
}
