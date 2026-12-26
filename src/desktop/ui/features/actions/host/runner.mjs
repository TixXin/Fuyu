import { MAX_BRANCH_DEPTH, renderTemplate } from "../../../../../../packages/plugin-market/src/actions/index.mjs";
import { stepTimeout, within } from "./steps.mjs";
import { turnedOffError } from "./turnedOff.mjs";
import { asText, localDate, stepError } from "./transform.mjs";
import { evaluateBranchWhen, inputKindFor, isTypedValue, publicTypedValue, toTypedValue } from "./typedValue.mjs";

export const ACTION_TIMEOUT_MS = 60_000;
export const MAX_EXECUTED_STEPS = 100;
const NO_OUTPUT = new Set(["show", "copy", "paste", "openUrl", "note"]);

function failureOf(error) {
  const code = typeof error?.code === "string" && error.code ? error.code : "failed";
  return { code, message: String(error?.message ?? error), ...(error?.data ? { data: error.data } : {}) };
}

function renderCond(text, values) {
  try {
    return renderTemplate(text, values);
  } catch (error) {
    throw stepError("bad-template", error.message);
  }
}

export async function runSteps({
  doc,
  input = "",
  params = {},
  secrets = {},
  steps,
  signal,
  deadline,
  now = new Date(),
  clock = performance,
  log = () => undefined,
  onStep = () => undefined,
  trace = null,
  confirmed = false,
  turnedOff = () => false,
}) {
  const v2 = doc?.format === 2;
  const initialInput = v2 || (input !== null && typeof input === "object") ? toTypedValue(input, inputKindFor(doc)) : input;
  const values = { input: initialInput, params, steps: {}, now: now.toISOString(), today: localDate(now) };
  const run = {
    v2,
    confirmed: confirmed === true,
    values,
    secrets,
    shown: [],
    ai: null,
    signal,
    budget: () => Math.max(1, Math.floor(deadline - clock.now())),
  };
  let output = null;
  let outputValue = null;
  let executed = 0;
  let lastType = "start";

  const executeList = async (list, depth, parent) => {
    if (depth > MAX_BRANCH_DEPTH) {
      throw stepError("too-deep", `branch steps cannot nest deeper than ${MAX_BRANCH_DEPTH} levels`);
    }
    for (let index = 0; index < list.length; index += 1) {
      const step = list[index];
      if (turnedOff()) return { state: "failed", output, ...(outputValue ? { outputValue } : {}), shown: run.shown, ai: run.ai, error: turnedOffError(executed, lastType) };
      executed += 1;
      lastType = step.type;
      if (executed > MAX_EXECUTED_STEPS) {
        throw stepError("too-many-steps", `exceeded maximum of ${MAX_EXECUTED_STEPS} executed steps`);
      }
      const number = executed;
      const top = parent ?? index + 1;
      const started = clock.now();
      onStep(number, step.type, top);
      try {
        if (signal.aborted) throw signal.reason?.isStep ? signal.reason : stepError("canceled", "canceled");
        if (step.type === "branch") {
          const matched = evaluateBranchWhen(step.when, run.values, renderCond);
          const ms = Math.round(clock.now() - started);
          trace?.push({ step: number, top, type: step.type, ok: true, output: matched ? "then" : "else", ms });
          log({ step: number, type: step.type, ms, ok: true });
          const next = matched ? step.then : Array.isArray(step.else) ? step.else : [];
          if (next.length > 0) {
            const sub = await executeList(next, depth + 1, top);
            if (sub) return sub;
            if (step.id && values.prev !== undefined) values.steps[step.id] = values.prev;
          }
          continue;
        }
        const executor = steps[step.type];
        if (typeof executor !== "function") throw stepError("bad-input", `unknown step type ${step.type}`);
        const value = await within(() => executor(step, run), Math.min(stepTimeout(step), run.budget()), signal);
        let text = null;
        if (!NO_OUTPUT.has(step.type)) {
          if (v2 || isTypedValue(value)) {
            const tv = toTypedValue(value);
            text = tv.text;
            if (step.id) values.steps[step.id] = tv;
            values.prev = tv;
            output = tv.text;
            outputValue = publicTypedValue(tv);
          } else {
            text = asText(value);
            if (step.id) values.steps[step.id] = text;
            values.prev = text;
            output = text;
          }
        }
        const ms = Math.round(clock.now() - started);
        trace?.push({ step: number, top, type: step.type, ok: true, output: text, ms });
        log({ step: number, type: step.type, ms, ok: true });
      } catch (error) {
        const failure = failureOf(error);
        const ms = Math.round(clock.now() - started);
        trace?.push({ step: number, top, type: step.type, ok: false, output: null, ms });
        log({ step: number, type: step.type, ms, ok: false, code: failure.code });
        return {
          state: failure.code === "canceled" ? "canceled" : "failed",
          output,
          ...(outputValue ? { outputValue } : {}),
          shown: run.shown,
          ai: run.ai,
          error: { step: number, type: step.type, ...failure },
        };
      }
    }
    return null;
  };

  const stopped = await executeList(doc.steps, 0);
  if (stopped) return stopped;
  return { state: "done", output, ...(outputValue ? { outputValue } : {}), shown: run.shown, ai: run.ai, error: null };
}
