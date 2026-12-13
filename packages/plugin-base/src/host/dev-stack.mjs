export const DEV_STACK_LIMIT = 4000;

export function isHostDevMode() {
  return process.argv.includes("--dev") || process.execArgv.includes("--enable-source-maps");
}

export function jsonOrUndefined(value) {
  if (value === undefined) return undefined;
  try {
    return JSON.parse(JSON.stringify(value));
  } catch {
    return undefined;
  }
}

export function extractDevStack(error) {
  if (typeof error?.data?.__devStack === "string" && error.data.__devStack) {
    return error.data.__devStack.slice(0, DEV_STACK_LIMIT);
  }
  if (typeof error?.stack === "string" && error.stack) {
    return error.stack.slice(0, DEV_STACK_LIMIT);
  }
  return undefined;
}

export function attachDevStack(data, error, includeStack) {
  if (!includeStack) return data;
  const stack = extractDevStack(error);
  if (!stack) return data;
  if (data === undefined) return { __devStack: stack };
  if (data !== null && typeof data === "object" && !Array.isArray(data)) {
    return { ...data, __devStack: stack };
  }
  return data;
}
