const vscode = require("vscode");
const { execFile } = require("node:child_process");
const path = require("node:path");
const { attachConfiguration, isPluginManifest, parseCheckOutput, toProblems } = require("./author-core.js");

const CHECK_TIMEOUT_MS = 120000;
const SEVERITY = { error: vscode.DiagnosticSeverity.Error, warning: vscode.DiagnosticSeverity.Warning };

async function readText(uri) {
  return Buffer.from(await vscode.workspace.fs.readFile(uri)).toString("utf8");
}

async function pluginRoots() {
  const files = await vscode.workspace.findFiles("**/package.json", "**/{node_modules,build,dist}/**", 200);
  const roots = [];
  for (const file of files) {
    try {
      if (isPluginManifest(await readText(file))) roots.push(path.dirname(file.fsPath));
    } catch {}
  }
  return roots.sort();
}

function rootOf(roots, file) {
  return roots.filter((root) => file === root || file.startsWith(root + path.sep)).sort((a, b) => b.length - a.length)[0] ?? null;
}

function runCheck(root) {
  return new Promise((resolve) => {
    execFile("npx", ["--no", "fuyu-plugin", "check", "--json"], { cwd: root, shell: process.platform === "win32", timeout: CHECK_TIMEOUT_MS, maxBuffer: 16 * 1024 * 1024 }, (error, stdout, stderr) => {
      resolve({ result: parseCheckOutput(stdout), stderr: String(stderr ?? ""), failed: error && !parseCheckOutput(stdout) ? String(error.message ?? error) : null });
    });
  });
}

function registerAuthorTools(context) {
  const diagnostics = vscode.languages.createDiagnosticCollection("fuyu-plugin");
  const output = vscode.window.createOutputChannel("Fuyu plugin");
  const checked = new Map();
  context.subscriptions.push(diagnostics, output);

  async function check(root) {
    const { result, stderr, failed } = await runCheck(root);
    for (const uri of checked.get(root) ?? []) diagnostics.delete(uri);
    if (!result) {
      output.appendLine(`fuyu-plugin check could not run in ${root}: ${failed ?? "no result"}`);
      if (stderr) output.appendLine(stderr);
      return null;
    }
    const manifest = vscode.Uri.file(path.join(root, "package.json"));
    const problems = toProblems(result, await readText(manifest).catch(() => ""));
    const byFile = new Map();
    for (const problem of problems) {
      const uri = problem.file === "package.json" ? manifest : vscode.Uri.file(path.resolve(root, problem.file));
      const range = new vscode.Range(problem.line, problem.column, problem.line, problem.column + problem.length);
      const diagnostic = new vscode.Diagnostic(range, problem.message, SEVERITY[problem.severity]);
      diagnostic.source = "fuyu-plugin";
      if (problem.code) diagnostic.code = problem.code;
      const key = uri.toString();
      if (!byFile.has(key)) byFile.set(key, { uri, list: [] });
      byFile.get(key).list.push(diagnostic);
    }
    for (const { uri, list } of byFile.values()) diagnostics.set(uri, list);
    checked.set(root, [...byFile.values()].map((entry) => entry.uri));
    return result;
  }

  async function checkCommand() {
    const roots = await pluginRoots();
    if (roots.length === 0) {
      void vscode.window.showInformationMessage("No Fuyu plugin here: no package.json with a fuyu section in this workspace.");
      return;
    }
    const active = vscode.window.activeTextEditor?.document.uri.fsPath;
    const root = (active && rootOf(roots, active)) ?? (roots.length === 1 ? roots[0] : await vscode.window.showQuickPick(roots, { placeHolder: "Which plugin?" }));
    if (!root) return;
    const result = await vscode.window.withProgress({ location: vscode.ProgressLocation.Window, title: "fuyu-plugin check" }, () => check(root));
    if (!result) {
      void vscode.window.showWarningMessage("fuyu-plugin check did not run; see the Fuyu plugin output. Is fuyu-plugin installed in the plugin project (npm install)?");
      return;
    }
    const summary = result.ok ? `fuyu-plugin check: ok${result.warnings.length ? ` with ${result.warnings.length} warning(s)` : ""}` : `fuyu-plugin check: ${result.errors.length} error(s)`;
    void vscode.window.setStatusBarMessage(summary, 8000);
  }

  context.subscriptions.push(vscode.commands.registerCommand("fuyu.checkPlugin", checkCommand));

  let saveTimer = null;
  context.subscriptions.push(
    vscode.workspace.onDidSaveTextDocument((document) => {
      if (!vscode.workspace.getConfiguration("fuyu").get("checkOnSave", false)) return;
      clearTimeout(saveTimer);
      saveTimer = setTimeout(async () => {
        const root = rootOf(await pluginRoots(), document.uri.fsPath);
        if (root) await check(root);
      }, 500);
    }),
  );

  const provider = {
    async provideDebugConfigurations() {
      return (await pluginRoots()).length > 0 ? [attachConfiguration()] : [];
    },
  };
  context.subscriptions.push(
    vscode.debug.registerDebugConfigurationProvider("node", provider, vscode.DebugConfigurationProviderTriggerKind.Initial),
    vscode.debug.registerDebugConfigurationProvider("node", provider, vscode.DebugConfigurationProviderTriggerKind.Dynamic),
  );
}

module.exports = { registerAuthorTools };
