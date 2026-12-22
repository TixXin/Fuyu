import { contentPrint } from "./gate.mjs";
import { actionError } from "./store.mjs";

const SOURCE = Symbol.for("fuyu.plugin-source");

const sameContent = (before, after) => Boolean(before) && contentPrint(before) === contentPrint(after);

export function pluginNameOf(ctx, plugin) {
  const entry = ctx.loader ? [...ctx.loader.entries()].find((item) => item.options?.id === plugin) : null;
  return entry?.options[SOURCE]?.displayName ?? null;
}

export function createOwnership({ state, exists, nameOf }) {
  let owners = {};
  let chain = Promise.resolve();

  const ownerOf = (id) => (Object.hasOwn(owners, id) && typeof owners[id]?.plugin === "string" ? owners[id] : null);

  return {
    load(saved) {
      owners = { ...(saved?.owners ?? {}) };
    },
    exclusive(task) {
      const run = chain.then(task);
      chain = run.catch(() => undefined);
      return run;
    },
    assertMayChange(id, plugin) {
      if (plugin === null || typeof id !== "string" || !exists(id) || ownerOf(id)?.plugin === plugin) return;
      throw actionError("not-owner", `the plugin ${plugin} did not make the action ${id}, so it cannot change or remove it`);
    },
    async saved(id, before, after, plugin) {
      if (sameContent(before, after)) return;
      const owner = plugin === null ? null : { plugin, changed: Boolean(before) };
      await state.update((next) => {
        next.pluginSaved = { ...(next.pluginSaved ?? {}) };
        next.owners = { ...(next.owners ?? {}) };
        if (plugin === null) {
          delete next.pluginSaved[id];
          delete next.owners[id];
        } else {
          next.pluginSaved[id] = true;
          next.owners[id] = { ...owner };
          delete next.confirmed[id];
        }
      });
      if (owner) owners[id] = owner;
      else delete owners[id];
    },
    async synced(id, before, after) {
      if (sameContent(before, after)) return;
      await state.update((next) => {
        delete next.confirmed[id];
        if (next.owners) delete next.owners[id];
      });
      delete owners[id];
    },
    forget(id) {
      delete owners[id];
    },
    authorOf(id) {
      const owner = ownerOf(id);
      return owner ? { plugin: owner.plugin, name: nameOf(owner.plugin), changed: owner.changed === true } : null;
    },
  };
}
