const PASSED = new Set(["bad-params", "timeout", "peer-gone", "unsupported", "empty-text", "no-secret", "no-address", "engine-failed"]);
const RENAMED = { inactive: "peer-gone", "translation.noKey": "no-secret", "translation.noAddress": "no-address", "translation.empty": "empty-text", "ai.empty": "empty-text" };
const CALLER_MISTAKES = /^(translation\.(tooLong|direction|provider|url[A-Za-z]*|modelLong|noModel)|ai\.(messages|tooLong|image))$/;

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

function translatorError(code, message, data) {
  return Object.assign(new Error(message), { code, ...(data ? { data } : {}) });
}

export function serviceCode(reason) {
  if (typeof reason !== "string") return "failed";
  if (PASSED.has(reason)) return reason;
  if (Object.hasOwn(RENAMED, reason)) return RENAMED[reason];
  if (CALLER_MISTAKES.test(reason)) return "bad-params";
  return reason.includes(".") ? "engine-failed" : "failed";
}

export function fromRust(error) {
  const reason = error?.code;
  const data = { reason: typeof reason === "string" ? reason : "failed" };
  if (isObject(error?.data?.args)) data.args = error.data.args;
  if (typeof error?.data?.detail === "string") data.detail = error.data.detail;
  return translatorError(serviceCode(reason), String(error?.message ?? error), data);
}

export function unwrapTranslatorError(error) {
  const { code, message, data } = error ?? {};
  if (typeof data?.reason !== "string" || data.reason === "failed") return error;
  return { code: data.reason, message: typeof message === "string" ? message : String(code), args: data.args, detail: data.detail };
}
