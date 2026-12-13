import { HIGH_RISK_SERVICES, OPEN_SCHEMES, renderTemplate, renderValue, urlTarget } from "../../../../../../packages/plugin-market/src/actions/index.mjs";
import { DEFAULT_HTTP_TIMEOUT_MS } from "./http.mjs";
import { DEFAULT_RUN_TIMEOUT_MS } from "./program.mjs";
import { asText, jsonAt, parseJson, stepError, transformText } from "./transform.mjs";
import { isTypedValue, resolveRef, toTypedValue, unwrapTypedValue } from "./typedValue.mjs";

const HIGH_RISK_SET = new Set(HIGH_RISK_SERVICES);

export const STEP_TIMEOUT_MS = 10_000;
export const COMMAND_TIMEOUT_MS = 30_000;
export const AI_TIMEOUT_MS = 60_000;
export const MAX_STEP_OUTPUT = 1024 * 1024;

export function within(work, ms, signal) {
  return new Promise((resolve, reject) => {
    let timer = null;
    const onAbort = () => done(reject, signal.reason?.isStep ? signal.reason : stepError("canceled", "canceled"));
    const done = (settle, value) => {
      clearTimeout(timer);
      signal?.removeEventListener("abort", onAbort);
      settle(value);
    };
    if (signal?.aborted) return onAbort();
    timer = setTimeout(() => done(reject, stepError("timeout", `did not finish within ${ms} ms`)), ms);
    signal?.addEventListener("abort", onAbort, { once: true });
    Promise.resolve()
      .then(work)
      .then(
        (value) => done(resolve, value),
        (error) => done(reject, error),
      );
  });
}

function render(text, values) {
  try {
    return renderTemplate(text, values);
  } catch (error) {
    throw stepError("bad-template", error.message);
  }
}

function serviceFailure(service, error) {
  if (error?.isStep) return error;
  if (error?.code === "not-ready" || error?.code === "peer-gone") return stepError("unavailable", `${service} is not available: its plugin is off or not running`);
  return stepError(typeof error?.code === "string" ? error.code : "failed", `${service}: ${error?.message ?? error}`);
}

function commandFailure(service, plugin, command, error) {
  const inside = (error?.code === "not-ready" || error?.code === "peer-gone") && error.data?.service !== service;
  return inside ? stepError(error.code, `the command ${command} of ${plugin} failed: ${error.message}`) : serviceFailure(service, error);
}

async function call(service, work) {
  try {
    return await work();
  } catch (error) {
    throw serviceFailure(service, error);
  }
}

function capped(text) {
  if (text.length > MAX_STEP_OUTPUT) throw stepError("too-large", `the output is longer than ${MAX_STEP_OUTPUT} characters`);
  return text;
}

function cappedValue(value) {
  capped(asText(value));
  return value;
}

function buildIntentPayload(step, run) {
  const fromRaw = step.inputFrom !== undefined ? resolveRef(step.inputFrom, run.values) : undefined;
  const fromTyped = fromRaw !== undefined ? toTypedValue(fromRaw) : null;
  const base =
    fromTyped && fromTyped.value && typeof fromTyped.value === "object" && !Array.isArray(fromTyped.value) && typeof fromTyped.value.type === "string"
      ? { ...fromTyped.value }
      : fromTyped
        ? {
            type: fromTyped.kind,
            ...(fromTyped.kind === "url"
              ? { url: fromTyped.text, text: fromTyped.text }
              : fromTyped.kind === "file" || fromTyped.kind === "image"
                ? { path: fromTyped.text }
                : fromTyped.kind === "files"
                  ? { paths: Array.isArray(fromTyped.value) ? fromTyped.value : [fromTyped.text] }
                  : fromTyped.kind === "json" || fromTyped.kind.startsWith("json/")
                    ? { data: fromTyped.value }
                    : { text: fromTyped.text }),
          }
        : {};
  const payload = { ...base, ...(step.payloadType ? { type: step.payloadType } : {}) };
  if (step.text !== undefined) payload.text = render(step.text, run.values);
  if (step.url !== undefined) payload.url = render(step.url, run.values);
  if (step.path !== undefined) payload.path = render(step.path, run.values);
  if (Array.isArray(step.paths)) payload.paths = step.paths.map((item) => render(item, run.values));
  if (step.data !== undefined) payload.data = renderValue(step.data, run.values);
  return payload;
}

function sameTarget(template, url) {
  const expected = urlTarget(template, OPEN_SCHEMES);
  let actual;
  try {
    actual = new URL(url);
  } catch {
    throw stepError("bad-url", "the address is not valid after filling in the template");
  }
  if (expected.error || actual.protocol !== `${expected.scheme}:` || (expected.host !== null && actual.host !== expected.host)) {
    throw stepError("bad-url", "the address no longer points to the site written in the action");
  }
}

function localized(text, values) {
  if (typeof text === "string") {
    const value = render(text, values);
    return { "zh-CN": value, en: value };
  }
  return { "zh-CN": render(text["zh-CN"] ?? text.en ?? "", values), en: render(text.en ?? text["zh-CN"] ?? "", values) };
}

function hasHeader(headers, name) {
  return Object.keys(headers).some((key) => key.toLowerCase() === name);
}

export function createSteps(deps) {
  const s = deps.services;
  return {
    transform: (step, run) => {
      if (run.v2 && step.op === "json-get") {
        return cappedValue(jsonAt(parseJson(render(step.text, run.values)), step.path));
      }
      return capped(transformText(step, render(step.text, run.values), step.replacement === undefined ? "" : render(step.replacement, run.values)));
    },
    show: (step, run) => {
      run.shown.push({ text: localized(step.text, run.values), actions: [...(step.actions ?? [])] });
    },
    copy: async (step, run) => {
      const text = render(step.text, run.values);
      if (text.trim() === "") throw stepError("empty", "there is no text to copy");
      await call("clipboard/v1", () => s.clipboard.copyText({ text }));
    },
    paste: async (step, run) => {
      const text = render(step.text, run.values);
      if (text === "") throw stepError("empty", "there is no text to paste");
      await call("clipboard/v1", () => s.clipboard.pasteText({ text, enter: step.enter === true }));
    },
    openUrl: async (step, run) => {
      const url = render(step.url, run.values);
      sameTarget(step.url, url);
      await deps.openUrl(url);
    },
    todo: async (step, run) => {
      const title = render(step.title, run.values).trim();
      if (title === "") throw stepError("empty", "the to-do has no title");
      const params = { title };
      for (const field of ["date", "project", "note"]) {
        if (step[field] === undefined) continue;
        const value = render(step[field], run.values);
        if (value !== "") params[field] = value;
      }
      const added = await call("todos/v1", () => s.todos.add(params));
      return asText(added?.id);
    },
    note: async (step, run) => {
      const append = render(step.append, run.values);
      if (append === "") throw stepError("empty", "there is no text to add to the note");
      await call("todos/v1", () => s.todos.setNote({ append }));
    },
    http: async (step, run) => {
      const url = render(step.url, run.values);
      sameTarget(step.url, url);
      const withSecret = { ...run.values, secret: run.secrets };
      const headers = Object.fromEntries(Object.entries(step.headers ?? {}).map(([name, value]) => [name, render(value, withSecret)]));
      let body;
      if (step.json !== undefined) {
        body = JSON.stringify(renderValue(step.json, withSecret));
        if (!hasHeader(headers, "content-type")) headers["Content-Type"] = "application/json";
      } else if (step.body !== undefined) body = render(step.body, withSecret);
      const text = await deps.http({ fetch: deps.fetch, method: step.method, url, headers, body, timeoutMs: Math.min(step.timeoutMs ?? DEFAULT_HTTP_TIMEOUT_MS, run.budget()), signal: run.signal });
      if (step.pick !== undefined) {
        const picked = jsonAt(parseJson(text), step.pick);
        return run.v2 ? cappedValue(picked) : asText(picked);
      }
      return text;
    },
    ai: async (step, run) => {
      const status = await s.ai.status({}).catch(() => null);
      if (!status?.ready) throw stepError("ai-not-set", "AI is not set up: choose a model in Settings > AI services");
      const params = { text: render(step.text, run.values), task: step.task ?? "custom", ...(step.prompt === undefined ? {} : { prompt: render(step.prompt, run.values) }) };
      const answer = await call("translator/v1", () => s.translator.rewrite(params, { timeoutMs: Math.min(AI_TIMEOUT_MS, run.budget()) }));
      run.ai = { local: status.local === true };
      return capped(asText(answer?.text));
    },
    command: async (step, run) => {
      let args;
      if (step.args !== undefined) args = renderValue(step.args, run.values);
      else if (step.inputFrom !== undefined) {
        const refVal = resolveRef(step.inputFrom, run.values);
        const unwrapped = unwrapTypedValue(refVal);
        args = isTypedValue(refVal) ? { payload: unwrapped, text: refVal.text } : { input: unwrapped };
      }
      try {
        const answer = await s.commands.run({ plugin: step.plugin, command: step.command, ...(args === undefined ? {} : { args }) }, { timeoutMs: Math.min(COMMAND_TIMEOUT_MS, run.budget()) });
        return run.v2 ? cappedValue(answer) : capped(asText(answer));
      } catch (error) {
        if (error?.code === "not-running") throw Object.assign(stepError("plugin-missing", `the command ${step.command} of ${step.plugin} is not running: install or turn on ${step.plugin}`), { data: { plugin: step.plugin } });
        throw commandFailure("commands/v1", step.plugin, step.command, error);
      }
    },
    service: async (step, run) => {
      if (HIGH_RISK_SET.has(step.service) && run.confirmed !== true) {
        throw stepError("needs-confirm", `calling high-risk service ${step.service} requires explicit user confirmation`);
      }
      if (typeof deps.callService !== "function") {
        throw stepError("unavailable", `${step.service} is not available in this runner`);
      }
      const params =
        step.params !== undefined
          ? renderValue(step.params, run.values)
          : step.inputFrom !== undefined
            ? unwrapTypedValue(resolveRef(step.inputFrom, run.values))
            : undefined;
      const timeoutMs = Math.min(step.timeoutMs ?? STEP_TIMEOUT_MS, run.budget());
      const answer = await call(step.service, () => deps.callService(step.service, step.method, params, { timeoutMs }));
      const selected = step.pick !== undefined ? jsonAt(answer, step.pick) : answer;
      return run.v2 ? cappedValue(selected) : capped(asText(selected));
    },
    intent: async (step, run) => {
      if (!s.intents) throw stepError("unavailable", "intents/v1 is not available");
      const payload = buildIntentPayload(step, run);
      let plugin = step.plugin;
      let command = step.command;
      if (!plugin || !command) {
        const found = await call("intents/v1", () => s.intents.find({ accepts: payload.type }));
        const first = found?.targets?.[0];
        if (!first) throw stepError("not-found", `no enabled plugin accepts ${payload.type}`);
        plugin = first.plugin;
        command = first.command;
      }
      const dispatched = await s.intents.dispatch({ plugin, command, payload }, { timeoutMs: Math.min(COMMAND_TIMEOUT_MS, run.budget()) }).catch((error) => {
        throw commandFailure("intents/v1", plugin, command, error);
      });
      const result = dispatched?.open ?? dispatched?.output ?? null;
      return run.v2 ? cappedValue(result) : capped(asText(result));
    },
    run: (step, run) =>
      deps.runProgram({
        program: step.program,
        args: step.args.map((arg) => render(arg, run.values)),
        cwd: step.cwd,
        stdin: step.stdin === undefined ? undefined : render(step.stdin, run.values),
        timeoutMs: Math.min(step.timeoutMs ?? DEFAULT_RUN_TIMEOUT_MS, run.budget()),
        signal: run.signal,
      }),
  };
}

export function stepTimeout(step) {
  if (step.type === "http") return (step.timeoutMs ?? DEFAULT_HTTP_TIMEOUT_MS) + 1000;
  if (step.type === "run") return (step.timeoutMs ?? DEFAULT_RUN_TIMEOUT_MS) + 1000;
  if (step.type === "ai") return AI_TIMEOUT_MS;
  if (step.type === "command" || step.type === "intent") return COMMAND_TIMEOUT_MS;
  if (step.type === "service") return (step.timeoutMs ?? STEP_TIMEOUT_MS) + 1000;
  return STEP_TIMEOUT_MS;
}
