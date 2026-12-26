import { randomUUID } from "node:crypto";
import { isRefusedWrite } from "../../../../../../packages/plugin-base/src/host/data-file.mjs";
import { commandPreviews, confirmReason, contentPrint, resolveParams, shownPrint, trustOf, typedPreviews, typingReason } from "./gate.mjs";
import { ACTION_TIMEOUT_MS, runSteps } from "./runner.mjs";
import { actionError } from "./store.mjs";
import { stepError } from "./transform.mjs";

const RUN_ID = /^[A-Za-z0-9_-]{1,64}$/;
export const SURFACE_NAMES = new Set(["clipboard", "selection", "search", "island", "hotkey", "settings", "schedule"]);

export function createLauncher({ records, steps, secrets, state, authorOf = () => null, emit, log, now = () => new Date(), clock = performance, setTimer = setTimeout, clearTimer = clearTimeout }) {
  const runs = new Map();

  const startable = (id, options) => {
    const record = records.get(id);
    if (!record) throw actionError("not-found", `there is no action ${id}`);
    if (!record.available) throw actionError("unavailable", `the action ${id} is not made for this computer`);
    if (record.revoked) throw actionError("revoked", `the market has revoked ${id} ${record.revoked.version}`, { reason: record.revoked.reason });
    if (record.disabled && !(Object.hasOwn(options, "surface") && options.surface === "settings")) throw actionError("unavailable", `the action ${id} is turned off`);
    return record;
  };

  const launch = async (id, options = {}) => {
    const saved = await state.read();
    const record = startable(id, options);
    if (options.runId !== undefined && (typeof options.runId !== "string" || !RUN_ID.test(options.runId))) throw actionError("bad-params", "runId must be 1-64 letters, digits, - or _");
    const runId = options.runId ?? randomUUID();
    if (runs.has(runId)) throw actionError("busy", `the run ${runId} is still going`);
    const surface = SURFACE_NAMES.has(options.surface) ? options.surface : "settings";
    const { doc, summary } = record;
    const input =
      summary.input === "none"
        ? ""
        : summary.input === "text"
          ? typeof options.input === "string"
            ? options.input
            : ""
          : options.payload !== undefined
            ? options.payload
            : options.input ?? "";
    const base = { runId, actionId: id, output: null, shown: [], ai: null, error: null };
    const notifyOnFailure = typeof options.notifyOnFailure === "boolean" ? options.notifyOnFailure : undefined;
    const finish = (result) => {
      emit({ runId, actionId: id, surface, state: result.state, result, ...(notifyOnFailure === undefined ? {} : { notifyOnFailure }) });
      return result;
    };
    const waiting = (fields) => finish({ ...base, ...fields, ...(summary.input !== "none" ? { input } : {}) });
    if (summary.input === "text" && input.trim() === "") {
      return finish({ ...base, state: "failed", error: { step: 0, type: "input", code: "no-input", message: "this action needs text, and there was none" } });
    }
    if (summary.input !== "none" && summary.input !== "text" && (input === "" || input === null || input === undefined)) {
      return finish({ ...base, state: "failed", error: { step: 0, type: "input", code: "no-input", message: `this action needs ${summary.input} input, and there was none` } });
    }
    const resolved = resolveParams(doc, options.params, saved.params[id]);
    if (resolved.ask.length > 0) return waiting({ state: "needs-params", params: resolved.ask });
    let secretValues = {};
    if (summary.secrets.length > 0) {
      const got = await secrets.values(id, summary.secrets).catch(() => ({ values: {}, missing: [...summary.secrets] }));
      if (got.missing.length > 0) return waiting({ state: "needs-secrets", secrets: got.missing });
      secretValues = got.values;
    }
    const print = contentPrint(doc);
    const trust = Object.hasOwn(saved.confirmed, id) ? saved.confirmed[id] : undefined;
    const values = { input, params: resolved.values };
    const content = shownPrint(print, values);
    const agreed = Object.hasOwn(options, "content") && options.content === content;
    const confirmed = agreed && Object.hasOwn(options, "confirmed") && (options.confirmed === true || options.confirmed === "always") ? options.confirmed : false;
    const fromPlugin = !(Object.hasOwn(options, "byUser") && options.byUser === true);
    const found = confirmReason(summary, trust, print) ?? (fromPlugin && summary.risk === "high" ? "command" : null) ?? typingReason(doc, { fromPlugin, pluginSaved: Object.hasOwn(saved.pluginSaved ?? {}, id), trust, print });
    const by = trust?.content === print ? null : authorOf(id);
    const reason = found === "first" && by?.changed ? "changed" : found;
    if (reason && !confirmed) {
      return waiting({ state: "needs-confirm", confirm: { risk: summary.risk, reason, content, sentences: summary.sentences, commands: commandPreviews(doc, values), typed: typedPreviews(doc, values), ...(by ? { by } : {}) } });
    }
    const stamp = !reason && trust && typeof trust === "object" && trust.content === undefined;
    if (reason || stamp || Object.keys(resolved.keep).length > 0) {
      await state.update((next) => {
        if (reason) next.confirmed[id] = trustOf(summary, confirmed, next.confirmed[id], print);
        else if (stamp && next.confirmed[id]) next.confirmed[id] = { ...next.confirmed[id], content: print };
        if (Object.keys(resolved.keep).length > 0) next.params[id] = { ...(next.params[id] ?? {}), ...resolved.keep };
      });
    }
    startable(id, options);
    const controller = new AbortController();
    const entry = { id, controller, turnedOff: false };
    const trace = options.trace === true ? [] : null;
    runs.set(runId, entry);
    const timer = setTimer(() => controller.abort(stepError("timeout", `the action took longer than ${ACTION_TIMEOUT_MS / 1000} s`)), ACTION_TIMEOUT_MS);
    try {
      const result = await runSteps({
        doc,
        input,
        params: resolved.values,
        secrets: secretValues,
        steps,
        signal: controller.signal,
        deadline: clock.now() + ACTION_TIMEOUT_MS,
        now: now(),
        clock,
        log: (line) => log({ id, ...line }),
        onStep: (step, _type, top) => emit({ runId, actionId: id, surface, state: "running", step, top }),
        trace,
        confirmed: Boolean(confirmed || !reason),
        turnedOff: () => entry.turnedOff,
      });
      return finish({ ...base, ...result, ...(trace ? { trace } : {}) });
    } finally {
      clearTimer(timer);
      runs.delete(runId);
    }
  };

  const cancel = (runId, why = "canceled") => {
    const entry = runs.get(runId);
    if (!entry) return false;
    entry.controller.abort(stepError("canceled", why));
    return true;
  };

  const finishStepAndStop = (id) => {
    for (const entry of runs.values()) if (entry.id === id) entry.turnedOff = true;
  };

  const cancelAll = (why) => {
    for (const runId of [...runs.keys()]) cancel(runId, why);
  };

  return { launch, cancel, cancelAll, finishStepAndStop, running: () => runs.size };
}

export const STATE_RETRY_MS = 60_000;

export function createStateCache(store, { setTimer = setTimeout, onLate = () => {}, onJoined = () => {} } = {}) {
  let cached = null;
  let failure = null;
  let chain = Promise.resolve();
  let queued = 0;
  let joined = false;
  const retryLater = () => void setTimer(async () => {
    try {
      const saved = await store.readState();
      cached = saved;
      failure = null;
      onLate(saved);
    } catch {
      retryLater();
    }
  }, STATE_RETRY_MS);
  const read = async () => {
    if (failure) throw failure;
    try {
      return (cached ??= await store.readState());
    } catch (error) {
      if (!failure) retryLater();
      failure = error;
      throw error;
    }
  };
  const update = (change) => {
    queued += 1;
    const step = chain.catch(() => undefined).then(async () => {
      const save = async (saved) => {
        const next = structuredClone(saved);
        change(next);
        await store.writeState(next);
        cached = next;
      };
      try {
        await save(await read());
      } catch (error) {
        if (!isRefusedWrite(error)) throw error;
        await save(await store.readState());
        joined = true;
      }
    }).finally(() => {
      queued -= 1;
      if (queued > 0 || !joined) return;
      joined = false;
      onJoined(cached);
    });
    chain = step;
    return step;
  };
  const forget = (id) =>
    update((next) => {
      delete next.confirmed[id];
      delete next.params[id];
      if (next.disabled) delete next.disabled[id];
      if (next.imported) delete next.imported[id];
      if (next.revoked) delete next.revoked[id];
      if (next.pluginSaved) delete next.pluginSaved[id];
      if (next.owners) delete next.owners[id];
    });
  return { read, update, forget };
}
