import { readFileSync } from "node:fs";
import { join } from "node:path";
import { isSafeRelativePath, requirementsProblems } from "@fuyu/plugin-manifest";
import { readSources } from "./lint/source.mjs";

const USES_PROCESS = /\.\s*process\s*\.\s*(?:run|status)\s*\(/;
const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);

function checkRequirements(dir, app, appKey, errors) {
  const python = isObject(app.runtimes) ? app.runtimes.python : null;
  const file = isObject(python) ? python.requirements : undefined;
  if (typeof file !== "string" || !isSafeRelativePath(file)) return;
  const path = `${appKey}.runtimes.python.requirements`;
  let text;
  try {
    text = readFileSync(join(dir, ...file.split("/")), "utf8");
  } catch {
    errors.push({ path, code: "runtime-requirements", message: `${path} names ${file}, which is not in the plugin folder` });
    return;
  }
  for (const problem of requirementsProblems(text)) {
    errors.push({ path, code: "runtime-requirements", message: `${file} line ${problem.line}: ${problem.reason}; generate it with "uv pip compile --generate-hashes"` });
  }
}

export function checkProcess(dir, pkg, appKey) {
  const app = pkg?.[appKey];
  const errors = [];
  const warnings = [];
  if (!isObject(app)) return { errors, warnings };
  const declared = (isObject(app.binaries) && Object.keys(app.binaries).length > 0) || (isObject(app.runtimes) && Object.keys(app.runtimes).length > 0);
  const inject = isObject(app.inject) ? [app.inject.required, app.inject.optional].flatMap((list) => (Array.isArray(list) ? list : [])) : [];
  const experimental = Array.isArray(app.experimental) ? app.experimental : [];
  const uses = USES_PROCESS.test(readSources(dir).join("\n"));
  if ((declared || uses) && !experimental.includes("process")) {
    errors.push({ path: `${appKey}.experimental`, code: "process-experimental", message: `ctx.process is experimental: add "process" to ${appKey}.experimental` });
  }
  if (uses && !inject.includes("process")) {
    errors.push({ path: `${appKey}.inject`, code: "process-inject", message: `code uses ctx.process: add "process" to ${appKey}.inject.required or ${appKey}.inject.optional` });
  }
  if (uses && !declared) {
    errors.push({ path: `${appKey}.binaries`, code: "process-undeclared", message: `code uses ctx.process but declares nothing to run: list the program in ${appKey}.binaries or the runtime in ${appKey}.runtimes` });
  }
  if (declared && !uses) {
    warnings.push({ path: `${appKey}.binaries`, code: "process-unused", message: `${appKey}.binaries or ${appKey}.runtimes is declared, but no code calls ctx.process.run` });
  }
  checkRequirements(dir, app, appKey, errors);
  return { errors, warnings };
}
