import { isObject } from "./marketStore.mjs";

export function createPrivateMethods({ privates, stage, notifyChanged, media, snapshot, withActions, refreshOfficial }) {
  const changed = async () => {
    notifyChanged();
    const next = snapshot();
    await media.refreshed(privates.compose().doc, next.plugins);
    return next;
  };

  return {
    refresh: async (params = {}) => {
      let failure = null;
      let result = null;
      try {
        result = await refreshOfficial(params);
      } catch (error) {
        failure = error;
      }
      if (privates.list().length === 0) {
        if (failure) throw failure;
        return result;
      }
      await stage.run({ autoUpdate: !isObject(params) || params.autoUpdate !== false });
      const next = await changed();
      if (failure) throw failure;
      return withActions(next);
    },

    inspectSource: async (params) => privates.methods.inspectSource(params),

    addSource: async (params) => {
      const added = await privates.methods.addSource(params);
      await stage.run({ fetch: false });
      await changed();
      return added;
    },

    removeSource: async (params) => {
      const removed = privates.methods.removeSource(params);
      await changed();
      return removed;
    },

    refreshSource: async (params) => {
      const source = privates.find(params?.id);
      const { results } = await stage.run({ only: source.id });
      await changed();
      return { id: source.id, ok: results[0]?.ok === true, error: results[0]?.code ?? null };
    },
  };
}
