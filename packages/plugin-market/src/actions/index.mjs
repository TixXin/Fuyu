import { summarizeAction } from "./summary.mjs";
import { validateActionDocument } from "./validate.mjs";

export const MAX_ACTION_BYTES = 64 * 1024;

export { ACTION_FORMAT, ACTION_FORMATS, ACTION_FORMAT_V2, ACTION_SUFFIX, INPUTS, MATCHES, MAX_ACTION_KEYWORDS, MAX_PARAMS, MAX_STEPS, PARAM_TYPES, SURFACES, V1_INPUTS, actionKind, surfacesOf } from "./validate.mjs";
export { AI_TASKS, BRANCH_CONDITIONS, HIGH_RISK_SERVICES, HTTP_METHODS, MAX_BRANCH_DEPTH, MAX_HTTP_TIMEOUT_MS, MAX_INTENT_PATHS, MAX_RUN_TIMEOUT_MS, SHOW_ACTIONS, STEP_TYPES } from "./steps.mjs";
export { TRANSFORM_OPS } from "./transform.mjs";
export { MAX_REGEX } from "./context.mjs";
export { FILTERS, TYPED_VALUE_TAG, VARIABLES, parseTemplate, renderTemplate, renderValue, templateRefs } from "./template.mjs";
export { OPEN_SCHEMES, WEB_SCHEMES, urlTarget } from "./urls.mjs";
export { RISK_LEVELS, STEP_RISKS, commandLine, summarizeAction } from "./summary.mjs";
export { REVIEW_TIERS, actionIdOfPath, actionPathOf, canonicalActionText, reviewActionText } from "./review.mjs";

export function checkAction(doc, options = {}) {
  const { kind, context } = validateActionDocument(doc, options);
  const ok = context.errors.length === 0;
  return { ok, kind, errors: context.errors, warnings: context.warnings, summary: ok ? summarizeAction(doc) : null };
}

export function checkActionText(text, options = {}) {
  const fail = (message) => ({ ok: false, kind: null, errors: [{ path: "", message }], warnings: [], summary: null });
  if (typeof text !== "string") return fail("must be the text of a .fuyu-action.json file");
  if (new TextEncoder().encode(text).length > MAX_ACTION_BYTES) return fail(`is larger than ${MAX_ACTION_BYTES} bytes`);
  let doc;
  try {
    doc = JSON.parse(text);
  } catch (error) {
    return fail(`is not valid JSON: ${error.message}`);
  }
  return checkAction(doc, options);
}
