import { actionsV1, aiV1, clipboardV1, commandsV1, defineService, intentsV1, secretsV1, todosV1, translatorV1 } from "@fuyu/plugin-services";
import { guardMethods, launchMarked, ownedCallerOf, runOptionsFor, saveFromFor } from "./callers.mjs";
import { availableHere, clipboardSpecOf, commandIdOf, commandTitleOf, entryOf, langOf } from "./entries.mjs";
import { setupHintOf } from "./gate.mjs";
import { httpRequest } from "./http.mjs";
import { createLauncher, createStateCache } from "./launch.mjs";
import { startActionsMirror } from "./mirror.mjs";
import { createOwnership, pluginNameOf } from "./ownership.mjs";
import { openExternal, runProgram } from "./program.mjs";
import { createActionScheduler } from "./scheduler.mjs";
import { SEARCH_SOURCE, actionSearchSource } from "./searchSource.mjs";
import { createActionSecrets } from "./secrets.mjs";
import { createSteps } from "./steps.mjs";
import { actionError, createActionStore, fileNameOf } from "./store.mjs";

export const name = "actions";
export const inject = { commands: null, settings: null, http: null };

const IMPORT_SOURCES = ["file", "link"];
const SAVE_SOURCES = [...IMPORT_SOURCES, "market"];

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

function idOf(params, method) {
  if (!isObject(params) || typeof params.id !== "string" || params.id === "") throw actionError("bad-params", `actions/v1.${method} needs { id }`);
  return params.id;
}

export function apply(ctx) {
  const logger = ctx.logger("actions");
  const store = createActionStore(ctx.dataDir, { log: (message) => logger.warn(message) });
  const state = createStateCache(store, { setTimer: (callback, ms) => ctx.setTimeout(callback, ms), onLate: (saved) => adoptLate(saved) });
  const services = {
    clipboard: ctx.services.get(clipboardV1),
    todos: ctx.services.get(todosV1),
    translator: ctx.services.get(translatorV1),
    ai: ctx.services.get(aiV1),
    commands: ctx.services.get(commandsV1),
    intents: ctx.services.get(intentsV1),
  };
  const secrets = createActionSecrets(ctx.services.get(secretsV1));
  const steps = createSteps({
    services,
    callService: (serviceName, method, params, options) => {
      const def = defineService(serviceName, { methods: { [method]: true } });
      return ctx.services.get(def)[method](params, options);
    },
    fetch: (input, init) => ctx.http.fetch(input, init),
    http: httpRequest,
    openUrl: (url) => openExternal(url),
    runProgram,
  });
  const records = new Map();
  let broken = [];
  let provider = null;
  let clip = null;
  const commandOffs = new Map();

  const ownership = createOwnership({
    state,
    exists: (id) => records.has(id) || broken.some((item) => item.id?.toLowerCase() === id.toLowerCase()),
    nameOf: (plugin) => pluginNameOf(ctx, plugin),
  });

  const launcher = createLauncher({
    records,
    steps,
    secrets,
    state,
    authorOf: ownership.authorOf,
    emit: (event) => void provider?.emit("run", event),
    log: ({ id, step, type, ms, ok, code }) => logger.info(`${id} step ${step} ${type} ${ms} ms ${ok ? "ok" : `failed (${code})`}`),
  });
  ctx.effect(() => () => launcher.cancelAll("the actions plugin stopped"), "actions.runs");

  const launchFromEntry = launchMarked(launcher.launch, () => ctx.services.startedByUser());

  const fromClipboard = async (id, context) => {
    const result = await launchFromEntry(id, { input: context?.item?.text ?? "", surface: context?.surface === "selection" ? "selection" : "clipboard" });
    if (result.state === "failed") throw new Error(`step ${result.error.step} (${result.error.type}): ${result.error.message}`);
    if (result.state !== "done") return { text: null };
    const shown = result.shown.at(-1);
    return { text: shown ? shown.text[langOf(context?.locale)] : result.output };
  };

  const fromHotkey = async (id, args) => {
    const record = records.get(id);
    if (!record) return;
    let input = typeof args?.text === "string" ? args.text : "";
    if (record.summary.input === "text" && input.trim() === "") {
      input = (await services.clipboard.history({ limit: 1 }).catch(() => null))?.items?.[0]?.text ?? "";
    }
    await launchFromEntry(id, { input, surface: "hotkey" }).catch((error) => logger.warn(`${id} could not start: ${error?.code ?? "failed"}`));
  };

  const dropClip = (id) => {
    clip?.offs.get(id)?.();
    clip?.offs.delete(id);
  };
  const addClip = (record) => {
    dropClip(record.doc.id);
    if (!clip || !record.available || record.disabled || record.revoked) return;
    const spec = clipboardSpecOf(record.doc, record.summary, fromClipboard);
    if (spec) clip.offs.set(record.doc.id, clip.api.register(spec));
  };
  ctx.inject(["clipboard.actions"], (inner) => {
    const current = { api: inner.clipboardActions, offs: new Map() };
    clip = current;
    for (const record of records.values()) addClip(record);
    inner.effect(() => () => {
      if (clip === current) clip = null;
    }, "actions.clipboardActions");
  });

  const unregister = (id) => {
    dropClip(id);
    commandOffs.get(id)?.();
    commandOffs.delete(id);
  };
  const register = (record) => {
    unregister(record.doc.id);
    records.set(record.doc.id, record);
    addClip(record);
    if (record.command && record.available && !record.disabled && !record.revoked) {
      const id = record.doc.id;
      commandOffs.set(id, ctx.commands.register(record.command, (args) => void fromHotkey(id, args), { title: commandTitleOf(record.doc), keybinding: record.doc.keybinding }));
    }
  };
  let disabled = {};
  let imported = {};
  let revoked = {};
  const importedOf = (id) => (IMPORT_SOURCES.includes(imported[id]?.from) ? imported[id].from : null);
  const revokedOf = (doc) => (revoked[doc.id] && revoked[doc.id].version === doc.version ? { version: doc.version, reason: revoked[doc.id].reason } : null);
  const recordOf = ({ doc, summary }) => ({ doc, summary, available: availableHere(doc), disabled: disabled[doc.id] === true, imported: importedOf(doc.id), revoked: revokedOf(doc), command: commandIdOf(doc, summary), missing: null });

  const refreshMissing = async (ids = [...records.keys()]) => {
    for (const id of ids) {
      const record = records.get(id);
      if (record) record.missing = await secrets.missing(id, record.summary.secrets).catch(() => record.missing);
    }
    const needing = [...records.values()].filter((record) => record.available && record.missing?.length).map((record) => ({ title: record.doc.title, names: record.missing }));
    const hint = setupHintOf(needing);
    await ctx.settings.setup?.(hint ? { needed: true, hint } : { needed: false });
  };

  const markImported = async (id, from) => {
    imported[id] = { from, at: Date.now() };
    await state.update((next) => {
      next.imported = { ...(next.imported ?? {}), [id]: imported[id] };
      delete next.confirmed[id];
    });
  };

  const fromMarket = async (id) => {
    delete imported[id];
    delete revoked[id];
    await state.update((next) => {
      if (next.imported) delete next.imported[id];
      if (next.revoked) delete next.revoked[id];
    });
  };

  const removeAction = async (id) => {
    const record = records.get(id);
    const removed = await store.remove(id);
    unregister(id);
    records.delete(id);
    if (removed) broken = broken.filter((item) => item.file.toLowerCase() !== fileNameOf(id).toLowerCase());
    for (const marks of [disabled, imported, revoked]) delete marks[id];
    ownership.forget(id);
    if (record) await secrets.clear(id, record.summary.secrets);
    await scheduler.removeByAction(id);
    await state.forget(id).catch(() => undefined);
    await refreshMissing([]).catch(() => undefined);
    return removed || Boolean(record);
  };

  let mirrorTrigger = () => undefined;
  const changed = (ids) => {
    void provider?.emit("changed", { ids });
    mirrorTrigger();
  };

  const scheduler = createActionScheduler({
    dataDir: ctx.dataDir,
    records,
    launch: (id, options) => launcher.launch(id, { ...options, byUser: true }),
    emitRun: (event) => void provider?.emit("run", event),
    onChanged: changed,
    log: (message) => logger.warn(message),
    setTimer: (callback, ms) => ctx.setTimeout(callback, ms),
    clearTimer: (dispose) => void dispose?.(),
  });
  ctx.effect(() => () => scheduler.stop(), "actions.schedules");

  const adopt = (saved) => {
    disabled = { ...(saved?.disabled ?? {}) };
    imported = { ...(saved?.imported ?? {}) };
    revoked = { ...(saved?.revoked ?? {}) };
    ownership.load(saved);
  };
  const adoptLate = (saved) => {
    adopt(saved);
    for (const record of [...records.values()]) register({ ...recordOf(record), missing: record.missing });
    scheduler.resync();
    changed([...records.keys()]);
  };

  let unreadable = null;
  const loaded = (async () => {
    await store.pruneTemps().catch(() => undefined);
    const read = await store.readAll().catch((error) => {
      logger.warn(`could not read ${store.dir}: ${error?.message ?? error}`);
      unreadable = error;
      return { actions: [], broken: [] };
    });
    broken = read.broken;
    adopt(await state.read().catch(() => null));
    for (const found of read.actions) register(recordOf(found));
    if (broken.length > 0) logger.warn(`${broken.length} action file(s) in ${store.dir} are not valid and were left out`);
    await refreshMissing().catch(() => undefined);
    await scheduler.start().catch((error) => logger.warn(`could not start action schedules: ${error?.message ?? error}`));
    if (records.size > 0) changed([...records.keys()]);
    mirrorTrigger();
  })();

  ctx.inject(["search.sources"], (inner) => {
    const api = inner.searchSources;
    api.register(actionSearchSource({ records, ready: () => loaded, launch: launchFromEntry, schedule: (callback, ms) => ctx.setTimeout(callback, ms) }));
    const off = ctx.services.get(actionsV1).on("changed", () => void api.changed(SEARCH_SOURCE));
    inner.effect(() => () => void off(), "actions.searchSources");
  });

  const known = async (params, method) => {
    await loaded;
    const id = idOf(params, method);
    const record = records.get(id);
    if (!record) throw actionError("not-found", `there is no action ${id}`);
    return record;
  };
  const secretName = (record, params, method) => {
    if (typeof params?.name !== "string" || !record.summary.secrets.includes(params.name)) {
      throw actionError("bad-params", `actions/v1.${method} needs the name of a secret the action uses (${record.summary.secrets.join(", ") || "none"})`);
    }
    return params.name;
  };
  const secretStatus = async (record) => {
    await refreshMissing([record.doc.id]);
    return { names: [...record.summary.secrets], missing: record.missing ?? [...record.summary.secrets] };
  };

  provider = ctx.services.provide(actionsV1, guardMethods({
    list: async () => {
      await loaded;
      await refreshMissing().catch(() => undefined);
      return { actions: [...records.values()].map(entryOf), broken };
    },
    get: async (params) => entryOf(await known(params, "get")),
    save: async (params, caller) => {
      await loaded;
      if (!isObject(params) || !isObject(params.doc)) throw actionError("bad-params", "actions/v1.save needs { doc }");
      const { from, plugin } = saveFromFor(params, caller);
      if (from !== undefined && !SAVE_SOURCES.includes(from)) throw actionError("bad-params", `actions/v1.save takes from: ${SAVE_SOURCES.join(", ")}`);
      return ownership.exclusive(async () => {
        await state.read();
        ownership.assertMayChange(params.doc.id, plugin);
        const before = typeof params.doc.id === "string" ? records.get(params.doc.id)?.doc : undefined;
        const saved = await store.save(params.doc);
        await ownership.saved(saved.doc.id, from === undefined ? before : undefined, saved.doc, plugin);
        if (from === "market") await fromMarket(saved.doc.id);
        else if (from !== undefined) await markImported(saved.doc.id, from);
        const record = recordOf(saved);
        register(record);
        scheduler.resync();
        await refreshMissing([record.doc.id]).catch(() => undefined);
        changed([record.doc.id]);
        return entryOf(record);
      });
    },
    remove: async (params, caller) => {
      await loaded;
      const id = idOf(params, "remove");
      return ownership.exclusive(async () => {
        const plugin = ownedCallerOf("remove", caller);
        if (plugin !== null && !records.has(id)) throw actionError("not-found", `there is no action ${id}`);
        await state.read();
        ownership.assertMayChange(id, plugin);
        const removed = await removeAction(id);
        if (removed) changed([id]);
        return { removed };
      });
    },
    run: async (params, caller) => {
      await loaded;
      return launcher.launch(idOf(params, "run"), runOptionsFor(params, caller));
    },
    setEnabled: async (params) => {
      const record = await known(params, "setEnabled");
      if (typeof params.enabled !== "boolean") throw actionError("bad-params", "actions/v1.setEnabled needs { id, enabled }");
      if (params.enabled && record.revoked) throw actionError("revoked", `the market has revoked ${record.doc.id} ${record.revoked.version}`, { reason: record.revoked.reason });
      const id = record.doc.id;
      if (params.enabled) delete disabled[id];
      else disabled[id] = true;
      await state.update((next) => {
        next.disabled = { ...(next.disabled ?? {}) };
        if (params.enabled) delete next.disabled[id];
        else next.disabled[id] = true;
      });
      register({ ...record, disabled: !params.enabled });
      scheduler.resync();
      changed([id]);
      return entryOf(records.get(id));
    },
    setRevoked: async (params) => {
      const record = await known(params, "setRevoked");
      const mark = params.revoked;
      if (mark !== null && !(isObject(mark) && typeof mark.version === "string" && isObject(mark.reason))) throw actionError("bad-params", "actions/v1.setRevoked needs { id, revoked: { version, reason } | null }");
      const id = record.doc.id;
      if (mark) revoked[id] = { version: mark.version, reason: mark.reason };
      else delete revoked[id];
      await state.update((next) => {
        next.revoked = { ...(next.revoked ?? {}) };
        if (mark) next.revoked[id] = revoked[id];
        else delete next.revoked[id];
      });
      register({ ...record, revoked: revokedOf(record.doc) });
      scheduler.resync();
      changed([id]);
      return entryOf(records.get(id));
    },
    cancel: (params) => {
      if (!isObject(params) || typeof params.runId !== "string") throw actionError("bad-params", "actions/v1.cancel needs { runId }");
      return { canceled: launcher.cancel(params.runId, "canceled by the user") };
    },
    secrets: async (params) => secretStatus(await known(params, "secrets")),
    setSecret: async (params) => {
      const record = await known(params, "setSecret");
      const name = secretName(record, params, "setSecret");
      if (typeof params.value !== "string" || params.value === "") throw actionError("bad-params", "actions/v1.setSecret needs a non-empty value");
      await secrets.set(record.doc.id, name, params.value);
      const status = await secretStatus(record);
      changed([record.doc.id]);
      return status;
    },
    removeSecret: async (params) => {
      const record = await known(params, "removeSecret");
      await secrets.remove(record.doc.id, secretName(record, params, "removeSecret"));
      const status = await secretStatus(record);
      changed([record.doc.id]);
      return status;
    },
    listSchedules: async () => {
      await loaded;
      return { schedules: scheduler.list() };
    },
    saveSchedule: async (params) => {
      await loaded;
      if (!isObject(params) || !isObject(params.schedule)) throw actionError("bad-params", "actions/v1.saveSchedule needs { schedule }");
      return scheduler.save(params.schedule);
    },
    removeSchedule: async (params) => {
      await loaded;
      return scheduler.remove(idOf(params, "removeSchedule"));
    },
    runSchedule: async (params) => {
      await loaded;
      return scheduler.runNow(idOf(params, "runSchedule"));
    },
  }));

  const mirror = startActionsMirror(ctx, {
    list: async () => {
      await loaded;
      if (unreadable) throw unreadable;
      await state.read();
      return {
        docs: [...records.values()].map((record) => record.doc),
        unknown: new Set(broken.map((item) => item.id).filter((id) => typeof id === "string")),
      };
    },
    save: async (doc) => {
      await loaded;
      await ownership.exclusive(async () => {
        const before = typeof doc?.id === "string" ? records.get(doc.id)?.doc : undefined;
        const saved = await store.save(doc);
        await ownership.synced(saved.doc.id, before, saved.doc);
        const record = recordOf(saved);
        register(record);
        scheduler.resync();
        await refreshMissing([record.doc.id]).catch(() => undefined);
        void provider?.emit("changed", { ids: [record.doc.id] });
      });
    },
    remove: async (id) => {
      await loaded;
      if (await ownership.exclusive(() => removeAction(id))) void provider?.emit("changed", { ids: [id] });
    },
  });
  mirrorTrigger = mirror.trigger;
}
