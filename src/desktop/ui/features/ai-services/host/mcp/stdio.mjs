import { spawn as nodeSpawn } from "node:child_process";
import { existsSync } from "node:fs";
import { homedir } from "node:os";
import { join, win32 } from "node:path";
import { mcpError } from "./session.mjs";

const STDERR_KEEP = 2000;
const KILL_AFTER_MS = 2000;
const MAX_LINE = 16 * 1024 * 1024;

export function expandHome(path) {
  if (path === "~") return homedir();
  return /^~[\\/]/.test(path) ? join(homedir(), path.slice(2)) : path;
}

function quoteForCmd(arg) {
  if (arg && !/[\s"&|<>^()%!]/.test(arg)) return arg;
  return `"${arg.replace(/(\\*)"/g, '$1$1\\"').replace(/(\\+)$/, "$1$1").replace(/%/g, '"^%"')}"`;
}

export function resolveCommand(command, args, { platform = process.platform, env = process.env, exists = existsSync } = {}) {
  const program = expandHome(command);
  if (platform !== "win32") return { file: program, args, verbatim: false };
  const { delimiter, extname, isAbsolute, join: joinWin } = win32;
  const exts = (env.PATHEXT ?? ".COM;.EXE;.BAT;.CMD").split(";").filter(Boolean).map((ext) => ext.toLowerCase());
  const candidates = (base) => (extname(base) ? [base] : exts.map((ext) => `${base}${ext}`));
  const dirs = isAbsolute(program) || /[\\/]/.test(program) ? [""] : (env.PATH ?? env.Path ?? "").split(delimiter).filter(Boolean);
  let found = null;
  for (const dir of dirs) {
    found = candidates(dir ? joinWin(dir, program) : program).find((path) => exists(path)) ?? null;
    if (found) break;
  }
  const file = found ?? program;
  if (!/\.(?:cmd|bat)$/i.test(file)) return { file, args, verbatim: false };
  const line = [file, ...args].map(quoteForCmd).join(" ");
  return { file: env.ComSpec ?? "cmd.exe", args: ["/d", "/s", "/c", `"${line}"`], verbatim: true };
}

export function stdioTransport(spec, { spawn = nodeSpawn, platform = process.platform, baseEnv = process.env } = {}) {
  const env = { ...baseEnv, ...(spec.path ? { PATH: spec.path } : {}), ...(spec.env ?? {}) };
  const { file, args, verbatim } = resolveCommand(spec.command, spec.args ?? [], { platform, env });
  const transport = { onMessage: null, onClose: null, protocolVersion: null };
  let stderr = "";
  let buffer = "";
  let ended = false;
  let child;
  try {
    child = spawn(file, args, {
      cwd: spec.cwd ? expandHome(spec.cwd) : undefined,
      env,
      stdio: ["pipe", "pipe", "pipe"],
      windowsHide: true,
      windowsVerbatimArguments: verbatim,
      shell: false,
    });
  } catch (error) {
    throw mcpError("connect-failed", `could not start ${spec.command}: ${error?.message ?? error}`);
  }
  const finish = (error) => {
    if (ended) return;
    ended = true;
    transport.onClose?.(error);
  };
  const said = () => (stderr.trim() ? `: ${stderr.trim().split(/\r?\n/).slice(-3).join(" ")}` : "");
  child.on("error", (error) => finish(mcpError("connect-failed", error?.code === "ENOENT" ? `${spec.command} was not found` : `could not start ${spec.command}: ${error?.message ?? error}`)));
  child.on("exit", (code, signal) => finish(mcpError("connect-failed", `${spec.command} exited with ${code ?? signal}${said()}`)));
  child.stdin.on("error", () => undefined);
  child.stderr.setEncoding("utf8");
  child.stderr.on("data", (chunk) => {
    stderr = (stderr + chunk).slice(-STDERR_KEEP);
  });
  child.stdout.setEncoding("utf8");
  child.stdout.on("data", (chunk) => {
    buffer += chunk;
    if (buffer.length > MAX_LINE) {
      buffer = "";
      return finish(mcpError("mcp-error", `${spec.command} sent a message larger than ${MAX_LINE} bytes`));
    }
    let at;
    while ((at = buffer.indexOf("\n")) >= 0) {
      const line = buffer.slice(0, at).trim();
      buffer = buffer.slice(at + 1);
      if (!line) continue;
      let message;
      try {
        message = JSON.parse(line);
      } catch {
        continue;
      }
      transport.onMessage?.(message);
    }
  });
  transport.send = (message) =>
    new Promise((resolve, reject) => {
      if (ended) return reject(mcpError("connect-failed", `${spec.command} is not running`));
      child.stdin.write(`${JSON.stringify(message)}\n`, (error) => (error ? reject(mcpError("connect-failed", error.message)) : resolve()));
    });
  transport.close = () =>
    new Promise((resolve) => {
      if (child.exitCode !== null || child.signalCode !== null) return resolve();
      const timer = setTimeout(() => {
        child.kill("SIGKILL");
        resolve();
      }, KILL_AFTER_MS);
      timer.unref?.();
      child.once("exit", () => {
        clearTimeout(timer);
        resolve();
      });
      child.stdin.end();
      child.kill("SIGTERM");
    });
  transport.pid = child.pid;
  return transport;
}
