#!/usr/bin/env node
import { readFileSync } from "node:fs";
import { homedir } from "node:os";
import { basename, dirname, posix, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { emitHookResult, normalizeHookInput } from "./protocol.mjs";
import { shellCommands } from "./shell.mjs";

const GIT_VALUE_FLAGS = new Set(["-C", "-c", "--git-dir", "--work-tree", "--namespace", "--super-prefix", "--config-env", "--attr-source"]);
const SHELL_WRAPPERS = new Set(["bash", "sh", "zsh", "dash", "ksh", "pwsh", "powershell", "cmd"]);
const RUNNERS = new Set(["pnpm", "npm", "npx", "yarn", "bun", "cargo", "tauri"]);
const KILLERS = new Set(["pkill", "killall", "taskkill", "stop-process", "spps"]);
const INLINE_RUNNERS = new Set(["node", "bun", "deno", "python", "python3", "ruby", "perl"]);
const TRANSPARENT_PREFIXES = new Set(["sudo", "env", "command", "nohup", "nice", "exec", "time", "xargs", "&"]);
const XARGS_VALUE_FLAGS = new Set(["-n", "-I", "-L", "-P", "-d", "-E", "-s", "-J", "--max-args", "--max-procs", "--replace", "--delimiter"]);
const TEXT_ONLY_COMMANDS = new Set(["echo", "printf", "write-host", "write-output", "rg", "grep", "egrep", "fgrep", "ag", "ack", "git", "gh", "orca"]);
const SAFE_ENV_NAMES = new Set([".env.example", ".env.sample", ".env.template", ".env.schema", ".env.dist", ".env.defaults"]);
const FILE_FLAG_NAMES = new Set(["-f", "--file", "-F", "--body-file", "--spec-file", "--path", "-i", "--input", "-o", "--output"]);
const PROTECTED_PROCESS = /(^|[^a-z0-9])(fuyu|orca)(\.exe|\.app)?($|[^a-z0-9])|com\.tixxin\.fuyu|com\.stablyai\.orca/i;

function baseCommand(word) {
  return String(word ?? "").replaceAll("\\", "/").split("/").pop().toLowerCase().replace(/\.(exe|cmd|bat|ps1)$/, "");
}

function normalizePathText(raw, { home = homedir(), env = process.env, base = "" } = {}) {
  if (!raw || typeof raw !== "string") return "";
  let text = raw.trim().replace(/^["']|["']$/g, "");
  if (!text) return "";
  const homeSlash = String(home ?? "").replaceAll("\\", "/").replace(/\/+$/, "");
  const appData = String(env.APPDATA ?? (homeSlash ? `${homeSlash}/AppData/Roaming` : "")).replaceAll("\\", "/").replace(/\/+$/, "");
  const localAppData = String(env.LOCALAPPDATA ?? (homeSlash ? `${homeSlash}/AppData/Local` : "")).replaceAll("\\", "/").replace(/\/+$/, "");
  text = text.replaceAll("\\", "/");
  text = text.replace(/^\/([a-zA-Z])(?=\/|$)/, (_, drive) => `${drive.toUpperCase()}:`);
  text = text.replace(/^~(?=\/|$)/, homeSlash || "~");
  text = text.replace(/^\$(\{HOME\}|HOME|env:USERPROFILE|\{USERPROFILE\}|USERPROFILE)(?=\/|$)/i, homeSlash || "~");
  text = text.replace(/^%(USERPROFILE|HOME)%(?=\/|$)/i, homeSlash || "~");
  text = text.replace(/^(\$(?:env:)?APPDATA|%APPDATA%)(?=\/|$)/i, appData || "__APPDATA__");
  text = text.replace(/^(\$(?:env:)?LOCALAPPDATA|%LOCALAPPDATA%)(?=\/|$)/i, localAppData || "__LOCALAPPDATA__");
  if (env.FUYU_HOME) {
    const fuyuHome = String(env.FUYU_HOME).replaceAll("\\", "/").replace(/\/+$/, "");
    text = text.replace(/^(\$(?:env:)?FUYU_HOME|\$\{FUYU_HOME\}|%FUYU_HOME%)(?=\/|$)/i, fuyuHome);
  }
  const driveMatch = text.match(/^([A-Za-z]:)(.*)$/);
  if (driveMatch) {
    const normalized = posix.normalize(driveMatch[2] || "/");
    return `${driveMatch[1].toUpperCase()}${normalized.startsWith("/") ? normalized : `/${normalized}`}`;
  }
  if (text.startsWith("/") || text.startsWith("~") || text.startsWith("__")) {
    return posix.normalize(text);
  }
  const baseSlash = String(base ?? "").replaceAll("\\", "/").replace(/\/+$/, "");
  if (baseSlash) {
    const baseDrive = baseSlash.match(/^([A-Za-z]:)(.*)$/);
    if (baseDrive) {
      const joined = posix.normalize(`${baseDrive[2] || "/"}/${text}`);
      return `${baseDrive[1].toUpperCase()}${joined.startsWith("/") ? joined : `/${joined}`}`;
    }
    if (baseSlash.startsWith("/")) return posix.normalize(`${baseSlash}/${text}`);
  }
  return posix.normalize(text);
}

function isUnder(target, prefix) {
  if (!target || !prefix) return false;
  const t = target.toLowerCase().replace(/\/+$/, "");
  const p = prefix.toLowerCase().replace(/\/+$/, "");
  return t === p || t.startsWith(`${p}/`);
}

export function sensitivePathReason(rawPath, options = {}) {
  const normalized = normalizePathText(rawPath, options);
  if (!normalized) return null;
  const lower = normalized.toLowerCase();
  const home = normalizePathText(options.home ?? homedir(), options);
  if (isUnder(normalized, home ? `${home}/.tauri` : "") || /(^|\/)\.tauri(\/|$)/.test(lower)) {
    return `禁止读写签名密钥目录 ~/.tauri（命中：${rawPath}）。`;
  }
  if (isUnder(normalized, home ? `${home}/.ssh` : "") || /(^|\/)\.ssh(\/|$)/.test(lower)) {
    return `禁止读写 SSH 凭据目录 ~/.ssh（命中：${rawPath}）。`;
  }
  const name = basename(lower);
  if ((name === ".env" || name.startsWith(".env.")) && !SAFE_ENV_NAMES.has(name)) {
    return `禁止读写密钥环境文件 ${name}（命中：${rawPath}）。`;
  }
  const fuyuRoots = [
    home ? `${home}/.fuyu` : "",
    home ? `${home}/Library/Application Support/com.tixxin.fuyu` : "",
    home ? `${home}/Library/WebKit/com.tixxin.fuyu` : "",
    home ? `${home}/AppData/Roaming/com.tixxin.fuyu` : "",
    home ? `${home}/AppData/Local/com.tixxin.fuyu` : "",
    home ? `${home}/AppData/Local/Fuyu` : "",
    options.env?.FUYU_HOME ? normalizePathText(options.env.FUYU_HOME, options) : "",
  ].filter(Boolean);
  for (const root of fuyuRoots) {
    if (isUnder(normalized, root)) {
      return `禁止读写用户浮屿数据目录（命中：${rawPath}）。`;
    }
  }
  if (
    /(^|\/)\.fuyu(\/|$)/.test(lower)
    || /\/library\/(application support|webkit)\/com\.tixxin\.fuyu(\.[^/]*)?(\/|$)/.test(lower)
    || /\/appdata\/(roaming|local)\/com\.tixxin\.fuyu(\.[^/]*)?(\/|$)/.test(lower)
    || /\/appdata\/local\/fuyu(\/|$)/.test(lower)
    || /^__(app|localapp)data__\/(com\.tixxin\.fuyu(\.[^/]*)?|fuyu)(\/|$)/.test(lower)
  ) {
    return `禁止读写用户浮屿数据目录（命中：${rawPath}）。`;
  }
  return null;
}

function checkGit(words) {
  let i = 1;
  while (i < words.length && words[i].startsWith("-")) {
    const flag = words[i];
    if (GIT_VALUE_FLAGS.has(flag)) i += 2;
    else i += 1;
  }
  const sub = (words[i] ?? "").toLowerCase();
  const rest = words.slice(i + 1);
  if (sub === "stash") return "禁止执行 git stash：共用工作区里包含其他会话的未提交改动。";
  if (sub === "reset" && rest.includes("--hard")) return "禁止执行 git reset --hard：会永久冲掉共用工作区里其他会话的改动。";
  if (sub === "rebase") return "禁止执行 git rebase：会改写其他会话依赖的提交历史并破坏共用工作区。";
  if (sub === "checkout" && rest.includes("--")) return "禁止执行 git checkout --：会丢弃共用工作区里未提交的改动。";
  if (sub === "clean") return "禁止执行 git clean：会删除共用工作区里其他会话新建的未跟踪文件。";
  if (sub === "push" && rest.some((w) => w === "--force" || w === "-f" || /^-[a-zA-Z]*f[a-zA-Z]*$/.test(w))) {
    return "禁止执行 git push --force / -f：不得强推覆盖远端历史。";
  }
  if (sub === "branch" && (rest.includes("-D") || (rest.includes("--delete") && rest.includes("--force")))) {
    return "禁止执行 git branch -D：不得强制删除分支。";
  }
  return null;
}

function checkGh(words) {
  const args = words.slice(1);
  const prIndex = args.indexOf("pr");
  const mergeIndex = prIndex >= 0 ? args.indexOf("merge", prIndex + 1) : -1;
  if (prIndex >= 0 && mergeIndex > prIndex && args.includes("--admin")) {
    return "禁止执行 gh pr merge --admin：不得绕过分支保护与 CI 必过项。";
  }
  return null;
}

function checkKiller(words, command, allCommands) {
  const text = words.slice(1).join(" ");
  if (PROTECTED_PROCESS.test(text)) {
    return `禁止强杀浮屿或 Orca 进程（命中：${words.join(" ")}）。`;
  }
  if (command.piped) {
    const upstream = allCommands
      .filter((other) => other !== command && other.pipeline === command.pipeline)
      .map((other) => other.words.join(" "))
      .join(" ");
    if (PROTECTED_PROCESS.test(upstream)) {
      return `禁止通过管道强杀浮屿或 Orca 进程（命中：${upstream} | ${words.join(" ")}）。`;
    }
  }
  return null;
}

function checkTauriDev(name, words) {
  if (name === "tauri") {
    return words.slice(1).find((w) => !w.startsWith("-")) === "dev"
      ? "禁止在共用工作区运行 tauri dev：会与用户正在运行的开发版浮屿冲突。"
      : null;
  }
  let i = 1;
  while (i < words.length) {
    const token = words[i];
    if (token === "-C" || token === "--dir" || token === "--filter" || token === "--prefix") {
      i += 2;
      continue;
    }
    if (token.startsWith("-") || token === "run" || token === "exec") {
      i += 1;
      continue;
    }
    break;
  }
  if (words[i]?.toLowerCase() === "tauri" && words[i + 1]?.toLowerCase() === "dev") {
    return "禁止在共用工作区运行 pnpm tauri dev：会与用户正在运行的开发版浮屿冲突。";
  }
  return null;
}

function extractInlineStrings(code) {
  const found = [];
  for (const match of String(code ?? "").matchAll(/["'`]([^"'`\n]{2,260})["'`]/g)) {
    found.push(match[1]);
  }
  return found;
}

function checkCommandSensitivePaths(command, options) {
  const name = baseCommand(command.words[0]);
  const baseWithCds = command.cds.length
    ? command.cds.reduce((acc, dir) => normalizePathText(dir, { ...options, base: acc }), options.base ?? "")
    : options.base ?? "";
  const pathOptions = { ...options, base: baseWithCds };
  for (const redirect of command.redirects) {
    const reason = sensitivePathReason(redirect.target, pathOptions);
    if (reason) return reason;
  }
  if (INLINE_RUNNERS.has(name)) {
    for (let i = 1; i < command.words.length; i += 1) {
      const w = command.words[i];
      if ((w === "-e" || w === "-c" || w === "--eval") && command.words[i + 1]) {
        for (const literal of extractInlineStrings(command.words[i + 1])) {
          const reason = sensitivePathReason(literal, pathOptions);
          if (reason) return reason;
        }
      }
    }
    for (const body of command.heredocs) {
      for (const literal of extractInlineStrings(body)) {
        const reason = sensitivePathReason(literal, pathOptions);
        if (reason) return reason;
      }
    }
  }
  if (TEXT_ONLY_COMMANDS.has(name)) {
    for (let i = 1; i < command.words.length; i += 1) {
      const w = command.words[i];
      if (FILE_FLAG_NAMES.has(w) && command.words[i + 1]) {
        const reason = sensitivePathReason(command.words[i + 1], pathOptions);
        if (reason) return reason;
      }
      const eq = w.match(/^(--[a-z-]+)=(.+)$/i);
      if (eq && FILE_FLAG_NAMES.has(eq[1].toLowerCase())) {
        const reason = sensitivePathReason(eq[2], pathOptions);
        if (reason) return reason;
      }
    }
    return null;
  }
  for (let i = 1; i < command.words.length; i += 1) {
    const w = command.words[i];
    if (!w) continue;
    if (w.startsWith("-")) {
      const eq = w.indexOf("=");
      if (eq > 0) {
        const reason = sensitivePathReason(w.slice(eq + 1), pathOptions);
        if (reason) return reason;
      }
      continue;
    }
    const reason = sensitivePathReason(w, pathOptions);
    if (reason) return reason;
  }
  return null;
}

function nestedShellPayloads(name, words) {
  const payloads = [];
  if (!SHELL_WRAPPERS.has(name)) return payloads;
  for (let i = 1; i < words.length; i += 1) {
    const flag = words[i].toLowerCase();
    if ((flag === "-c" || flag === "/c" || flag === "-command" || flag === "-lc") && words[i + 1]) {
      payloads.push({ text: words[i + 1], powershell: name === "pwsh" || name === "powershell" });
      i += 1;
    }
  }
  return payloads;
}

function unwrapPrefixWords(words) {
  let out = words.slice();
  while (out.length > 1) {
    const head = baseCommand(out[0]);
    if (!TRANSPARENT_PREFIXES.has(head)) break;
    out.shift();
    if (head === "env") {
      while (out.length && (out[0].startsWith("-") || /^[A-Za-z_]\w*=/.test(out[0]))) out.shift();
    } else if (head === "sudo" || head === "nice" || head === "command" || head === "xargs") {
      while (out.length && out[0].startsWith("-")) {
        const takesVal = (head === "sudo" && ["-u", "-g", "-C", "-h", "-p"].includes(out[0]))
          || (head === "nice" && out[0] === "-n")
          || (head === "xargs" && XARGS_VALUE_FLAGS.has(out[0]));
        out.shift();
        if (takesVal && out.length) out.shift();
      }
    }
  }
  return out;
}

function inspectShell(commandText, { powershell, base, home, env, depth = 0 }) {
  if (!commandText || depth > 3) return null;
  let commands;
  try {
    commands = shellCommands(commandText, { powershell });
  } catch {
    return null;
  }
  for (const command of commands) {
    if (!command.words.length && !command.redirects.length) continue;
    const words = unwrapPrefixWords(command.words);
    const effective = words === command.words ? command : { ...command, words };
    const name = baseCommand(words[0]);
    if (name === "git") {
      const hit = checkGit(words);
      if (hit) return hit;
    } else if (name === "gh") {
      const hit = checkGh(words);
      if (hit) return hit;
    } else if (KILLERS.has(name) || (name === "kill" && command.piped)) {
      const hit = checkKiller(words, command, commands);
      if (hit) return hit;
    } else if (RUNNERS.has(name)) {
      const hit = checkTauriDev(name, words);
      if (hit) return hit;
    }
    const pathHit = checkCommandSensitivePaths(effective, { base, home, env });
    if (pathHit) return pathHit;
    for (const payload of nestedShellPayloads(name, words)) {
      const nestedHit = inspectShell(payload.text, { powershell: payload.powershell, base, home, env, depth: depth + 1 });
      if (nestedHit) return nestedHit;
    }
  }
  return null;
}

export function safetyGate(input, { platform = process.platform, home = homedir(), env = process.env, root } = {}) {
  const normalized = normalizeHookInput(input, { platform });
  const base = normalized.cwd || root || "";
  if (normalized.kind === "read" || normalized.kind === "write") {
    return sensitivePathReason(normalized.filePath, { home, env, base });
  }
  if (normalized.kind === "shell") {
    return inspectShell(normalized.command, { powershell: normalized.powershell, base, home, env });
  }
  return null;
}

export function main() {
  let input;
  try {
    input = JSON.parse(readFileSync(0, "utf8"));
  } catch {
    return;
  }
  const root = resolve(dirname(fileURLToPath(import.meta.url)), "..", "..");
  const reason = safetyGate(input ?? {}, { root });
  emitHookResult(input, reason);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) main();
