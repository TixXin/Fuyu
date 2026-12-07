const SHELL_TOOLS = new Set(["Bash", "PowerShell"]);
const WRITE_TOOLS = new Set(["Write", "Edit", "MultiEdit", "NotebookEdit"]);
const READ_TOOLS = new Set(["Read"]);

export function isAntigravityInput(input) {
  return Boolean(input && typeof input === "object" && (input.hookEventName === "PreToolUse" || input.toolCall));
}

function looksPowerShell(command) {
  return /\b(Get-Content|Set-Content|Out-File|Stop-Process|Remove-Item|Copy-Item|Move-Item|Set-Location)\b|\$env:[A-Za-z_]/i.test(command);
}

export function normalizeHookInput(input, { platform = process.platform } = {}) {
  if (!input || typeof input !== "object") {
    return { protocol: "claude", kind: "other", tool_name: "", tool_input: {}, powershell: false, command: "", filePath: "" };
  }
  if (!isAntigravityInput(input)) {
    const toolName = String(input.tool_name ?? "");
    const toolInput = input.tool_input && typeof input.tool_input === "object" ? input.tool_input : {};
    const command = SHELL_TOOLS.has(toolName) ? String(toolInput.command ?? "") : "";
    const filePath = WRITE_TOOLS.has(toolName) || READ_TOOLS.has(toolName)
      ? String(toolInput.file_path ?? toolInput.notebook_path ?? "")
      : "";
    const kind = SHELL_TOOLS.has(toolName) ? "shell" : WRITE_TOOLS.has(toolName) ? "write" : READ_TOOLS.has(toolName) ? "read" : "other";
    return {
      ...input,
      protocol: "claude",
      kind,
      tool_name: toolName,
      tool_input: toolInput,
      powershell: toolName === "PowerShell" || (kind === "shell" && looksPowerShell(command)),
      command,
      filePath,
    };
  }
  const call = input.toolCall && typeof input.toolCall === "object" ? input.toolCall : {};
  const name = String(call.name ?? "");
  const args = call.args && typeof call.args === "object" ? call.args : {};
  const base = {
    protocol: "antigravity",
    session_id: input.conversationId ?? input.session_id,
    transcript_path: input.transcriptPath ?? input.transcript_path,
    cwd: input.cwd ?? input.workspacePaths?.[0],
    workspacePaths: input.workspacePaths,
  };
  if (name === "run_command") {
    const command = String(args.CommandLine ?? args.command ?? "");
    const powershell = platform === "win32" || looksPowerShell(command);
    return {
      ...base,
      kind: "shell",
      tool_name: powershell ? "PowerShell" : "Bash",
      tool_input: { command },
      powershell,
      command,
      filePath: "",
    };
  }
  if (name === "write_file" || name === "edit_file") {
    const filePath = String(args.Path ?? args.path ?? "");
    return {
      ...base,
      kind: "write",
      tool_name: name === "write_file" ? "Write" : "Edit",
      tool_input: { file_path: filePath },
      powershell: false,
      command: "",
      filePath,
    };
  }
  if (name === "read_file") {
    const filePath = String(args.Path ?? args.path ?? "");
    return {
      ...base,
      kind: "read",
      tool_name: "Read",
      tool_input: { file_path: filePath },
      powershell: false,
      command: "",
      filePath,
    };
  }
  return {
    ...base,
    kind: "other",
    tool_name: name,
    tool_input: args,
    powershell: false,
    command: "",
    filePath: "",
  };
}

export function emitHookResult(
  rawInput,
  reason,
  { stdout = process.stdout, stderr = process.stderr, setExitCode = (code) => { process.exitCode = code; } } = {},
) {
  if (isAntigravityInput(rawInput)) {
    const payload = reason ? { decision: "deny", reason } : { decision: "allow" };
    stdout.write(`${JSON.stringify(payload)}\n`);
    return;
  }
  if (!reason) return;
  stderr.write(`${reason}\n`);
  setExitCode(2);
}
