import { actionsV1, aiV1, clipboardV1, commandsV1, secretsV1, todosV1, translatorV1 } from "@fuyu/plugin-services";
import { availableHere, clipboardSpecOf, commandIdOf, commandTitleOf, entryOf, langOf } from "./entries.mjs";
import { setupHintOf } from "./gate.mjs";
import { httpRequest } from "./http.mjs";
import { createLauncher, createStateCache } from "./launch.mjs";
import { openExternal, runProgram } from "./program.mjs";
import { createActionSecrets } from "./secrets.mjs";
import { createSteps } from "./steps.mjs";
import { actionError, createActionStore } from "./store.mjs";

export const name = "actions";
export const inject = { commands: null, settings: null, http: null };

const IMPORT_SOURCES = ["file", "link"];

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

function idOf(params, method) {
  if (!isObject(params) || typeof params.id !== "string" || params.id === "") throw actionError("bad-params", `actions/v1.${method} needs { id }`);
  return params.id;
}

export function apply(ctx) {
  const logger = ctx.logger("actions");
  const store = createActionStore(ctx.dataDir);
  const state = createStateCache(store);
  const services = {
    clipboard: ctx.services.get(clipboardV1),
    todos: ctx.services.get(todosV1),
    translator: ctx.services.get(translatorV1),
    ai: ctx.services.get(aiV1),
    commands: ctx.services.get(commandsV1),
  };
  const secrets = createActionSecrets(ctx.services.get(secretsV1));
  const steps = createSteps({
    services,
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

  const launcher = createLauncher({
    records,
    steps,
    secrets,
    state,
    emit: (event) => void provider?.emit("run", event),
    log: ({ id, step, type, ms, ok, code }) => logger.info(`${id} step ${step} ${type} ${ms} ms ${ok ? "ok" : `failed (${code})`}`),
  });
  ctx.effect(() => () => launcher.cancelAll("the actions plugin stopped"), "actions.runs");

  const fromClipboard = async (id, context) => {
    const result = await launcher.launch(id, { input: context?.item?.text ?? "", surface: context?.surface === "selection" ? "selection" : "clipboard" });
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
    await launcher.launch(id, { input, surface: "hotkey" }).catch((error) => logger.warn(`${id} could not start: ${error?.code ?? "failed"}`));
  };

  const dropClip = (id) => {
    clip?.offs.get(id)?.();
    clip?.offs.delete(id);
  };
  const addClip = (record) => {
    dropClip(record.doc.id);
    if (!clip || !record.available || record.disabled) return;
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
    if (record.command && record.available && !record.disabled) {
      const id = record.doc.id;
      commandOffs.set(id, ctx.commands.register(record.command, (args) => void fromHotkey(id, args), { title: commandTitleOf(record.doc), keybinding: record.doc.keybinding }));
    }
  };
  let disabled = {};
  let imported = {};
  const importedOf = (id) => (IMPORT_SOURCES.includes(imported[id]?.from) ? imported[id].from : null);
  const recordOf = ({ doc, summary }) => ({ doc, summary, available: availableHere(doc), disabled: disabled[doc.id] === true, imported: importedOf(doc.id), command: commandIdOf(doc, summary), missing: null });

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

  const changed = (ids) => void provider?.emit("changed", { ids });

  const loaded = (async () => {
    const read = await store.readAll().catch((error) => {
      logger.warn(`could not read ${store.dir}: ${error?.message ?? error}`);
      return { actions: [], broken: [] };
    });
    broken = read.broken;
    const saved = await state.read().catch(() => null);
    disabled = { ...(saved?.disabled ?? {}) };
    imported = { ...(saved?.imported ?? {}) };
    for (const found of read.actions) register(recordOf(found));
    if (broken.length > 0) logger.warn(`${broken.length} action file(s) in ${store.dir} are not valid and were left out`);
    await refreshMissing().catch(() => undefined);
    if (records.size > 0) changed([...records.keys()]);
  })();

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

  provider = ctx.services.provide(actionsV1, {
    list: async () => {
      await loaded;
      await refreshMissing().catch(() => undefined);
      return { actions: [...records.values()].map(entryOf), broken };
    },
    get: async (params) => entryOf(await known(params, "get")),
    save: async (params) => {
      await loaded;
      if (!isObject(params) || !isObject(params.doc)) throw actionError("bad-params", "actions/v1.save needs { doc }");
      if (params.from !== undefined && !IMPORT_SOURCES.includes(params.from)) throw actionError("bad-params", `actions/v1.save takes from: ${IMPORT_SOURCES.join(" or ")}`);
      const saved = await store.save(params.doc);
      if (params.from !== undefined) await markImported(saved.doc.id, params.from);
      const record = recordOf(saved);
      register(record);
      await refreshMissing([record.doc.id]).catch(() => undefined);
      changed([record.doc.id]);
      return entryOf(record);
    },
    remove: async (params) => {
      await loaded;
      const id = idOf(params, "remove");
      const record = records.get(id);
      const removed = await store.remove(id);
      unregister(id);
      records.delete(id);
      delete disabled[id];
      delete imported[id];
      if (record) await secrets.clear(id, record.summary.secrets);
      await state.forget(id).catch(() => undefined);
      await refreshMissing([]).catch(() => undefined);
      if (removed || record) changed([id]);
      return { removed: removed || Boolean(record) };
    },
    run: async (params) => {
      await loaded;
      return launcher.launch(idOf(params, "run"), isObject(params) ? params : {});
    },
    setEnabled: async (params) => {
      const record = await known(params, "setEnabled");
      if (typeof params.enabled !== "boolean") throw actionError("bad-params", "actions/v1.setEnabled needs { id, enabled }");
      const id = record.doc.id;
      if (params.enabled) delete disabled[id];
      else disabled[id] = true;
      await state.update((next) => {
        next.disabled = { ...(next.disabled ?? {}) };
        if (params.enabled) delete next.disabled[id];
        else next.disabled[id] = true;
      });
      register({ ...record, disabled: !params.enabled });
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
  });
}
