import { stepTimeout, within } from "./steps.mjs";
import { asText, localDate, stepError } from "./transform.mjs";

export const ACTION_TIMEOUT_MS = 60_000;
const NO_OUTPUT = new Set(["show", "copy", "paste", "openUrl", "note"]);

function failureOf(error) {
  const code = typeof error?.code === "string" && error.code ? error.code : "failed";
  return { code, message: String(error?.message ?? error), ...(error?.data ? { data: error.data } : {}) };
}

export async function runSteps({ doc, input = "", params = {}, secrets = {}, steps, signal, deadline, now = new Date(), clock = performance, log = () => undefined, onStep = () => undefined, trace = null }) {
  const values = { input, params, steps: {}, now: now.toISOString(), today: localDate(now) };
  const run = { values, secrets, shown: [], ai: null, signal, budget: () => Math.max(1, Math.floor(deadline - clock.now())) };
  let output = null;
  for (let index = 0; index < doc.steps.length; index += 1) {
    const step = doc.steps[index];
    const number = index + 1;
    const started = clock.now();
    onStep(number, step.type);
    try {
      if (signal.aborted) throw signal.reason?.isStep ? signal.reason : stepError("canceled", "canceled");
      const executor = steps[step.type];
      if (typeof executor !== "function") throw stepError("bad-input", `unknown step type ${step.type}`);
      const value = await within(() => executor(step, run), Math.min(stepTimeout(step), run.budget()), signal);
      let text = null;
      if (!NO_OUTPUT.has(step.type)) {
        text = asText(value);
        if (step.id) values.steps[step.id] = text;
        values.prev = text;
        output = text;
      }
      const ms = Math.round(clock.now() - started);
      trace?.push({ step: number, type: step.type, ok: true, output: text, ms });
      log({ step: number, type: step.type, ms, ok: true });
    } catch (error) {
      const failure = failureOf(error);
      const ms = Math.round(clock.now() - started);
      trace?.push({ step: number, type: step.type, ok: false, output: null, ms });
      log({ step: number, type: step.type, ms, ok: false, code: failure.code });
      return { state: failure.code === "canceled" ? "canceled" : "failed", output, shown: run.shown, ai: run.ai, error: { step: number, type: step.type, ...failure } };
    }
  }
  return { state: "done", output, shown: run.shown, ai: run.ai, error: null };
}
