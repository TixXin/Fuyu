const INSPECT_PORT = 9229;
const DEBUG_NAME = "Fuyu: attach to the plugin host";

function attachConfiguration() {
  return {
    type: "node",
    request: "attach",
    name: DEBUG_NAME,
    address: "127.0.0.1",
    port: INSPECT_PORT,
    restart: true,
    sourceMaps: true,
    skipFiles: ["<node_internals>/**"],
  };
}

function isPluginManifest(text) {
  try {
    const pkg = JSON.parse(text.replace(/^\uFEFF/, ""));
    return Boolean(pkg && typeof pkg === "object" && pkg.fuyu && typeof pkg.fuyu === "object" && !Array.isArray(pkg.fuyu));
  } catch {
    return false;
  }
}

function parseCheckOutput(stdout) {
  const start = String(stdout).indexOf("{");
  if (start < 0) return null;
  try {
    const result = JSON.parse(String(stdout).slice(start));
    if (!result || !Array.isArray(result.errors) || !Array.isArray(result.warnings)) return null;
    return result;
  } catch {
    return null;
  }
}

function positionAt(text, offset) {
  const before = text.slice(0, offset).split("\n");
  return { line: before.length - 1, column: before[before.length - 1].length };
}

function locatePath(text, path) {
  const keys = String(path ?? "")
    .replace(/\[(\d+)\]/g, ".$1")
    .split(".")
    .filter((key) => key !== "" && !/^\d+$/.test(key));
  let from = 0;
  let found = null;
  for (const key of keys) {
    const pattern = new RegExp(`"${key.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}"\\s*:`, "g");
    pattern.lastIndex = from;
    const match = pattern.exec(text);
    if (!match) break;
    found = { offset: match.index, length: key.length + 2 };
    from = match.index + match[0].length;
  }
  if (!found) return { line: 0, column: 0, length: 1 };
  return { ...positionAt(text, found.offset), length: found.length };
}

function toProblems(result, manifestText) {
  const problems = [];
  const add = (issue, severity) => {
    const message = `${issue.message ?? ""}${issue.code ? ` [${issue.code}]` : ""}`;
    if (issue.file) {
      const line = Math.max(0, (Number(issue.line) || 1) - 1);
      const column = Math.max(0, (Number(issue.column) || 1) - 1);
      problems.push({ file: issue.file, line, column, length: 1, severity, message, code: issue.code ?? null });
      return;
    }
    const where = locatePath(manifestText, issue.path);
    problems.push({ file: "package.json", line: where.line, column: where.column, length: where.length, severity, message: issue.path ? `${issue.path}: ${message}` : message, code: issue.code ?? null });
  };
  for (const issue of result.errors) add(issue, "error");
  for (const issue of result.warnings) add(issue, "warning");
  return problems;
}

module.exports = { DEBUG_NAME, INSPECT_PORT, attachConfiguration, isPluginManifest, locatePath, parseCheckOutput, toProblems };
