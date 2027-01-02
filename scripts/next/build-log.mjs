import { spawn } from "node:child_process";
import { mkdirSync, renameSync, writeFileSync } from "node:fs";
import { join } from "node:path";

export const BUILD_LOG = "last-build.log";
export const PLUGIN_LOG = "last-plugins.log";
const MAX_BYTES = 512 * 1024;
const ANSI = new RegExp("\\u001b\\[[0-9;?]*[ -/]*[@-~]", "g");

export function stripAnsi(text) {
  return text.replace(ANSI, "");
}

function clampTail(text, limit = MAX_BYTES) {
  const buf = Buffer.from(text, "utf8");
  if (buf.length <= limit) return text;
  return "...[truncated]\n" + buf.subarray(buf.length - limit).toString("utf8");
}

export function formatBuildLog({ status, part, startedAt, finishedAt, exitCode, output = "" }) {
  const lines = [`status: ${status}`, `part: ${part}`, `started: ${startedAt}`];
  if (finishedAt) lines.push(`finished: ${finishedAt}`);
  if (exitCode !== undefined && exitCode !== null) lines.push(`exit: ${exitCode}`);
  const body = clampTail(stripAnsi(output)).trimEnd();
  return body ? `${lines.join("\n")}\n\n${body}\n` : `${lines.join("\n")}\n`;
}

export function writeBuildLog(dev, entry) {
  mkdirSync(dev, { recursive: true });
  const target = join(dev, entry.part === "plugins" ? PLUGIN_LOG : BUILD_LOG);
  const temp = `${target}.${process.pid}.tmp`;
  writeFileSync(temp, formatBuildLog(entry), "utf8");
  renameSync(temp, target);
}

function withColor(env) {
  if (!process.stdout.isTTY || env.CARGO_TERM_COLOR) return env;
  return { ...env, CARGO_TERM_COLOR: "always" };
}

export function runLogged(command, args, { cwd, env, dev, part, onSpawn } = {}) {
  const startedAt = new Date().toISOString();
  writeBuildLog(dev, { status: "building", part, startedAt });
  let output = "";
  let flushTimer = null;
  let settled = false;
  const scheduleFlush = () => {
    if (settled || flushTimer) return;
    flushTimer = setTimeout(() => {
      flushTimer = null;
      if (!settled) writeBuildLog(dev, { status: "building", part, startedAt, output });
    }, 1000);
  };
  const append = (chunk, stream) => {
    stream.write(chunk);
    output += chunk.toString("utf8");
    if (output.length > MAX_BYTES * 2) output = clampTail(output, MAX_BYTES);
    scheduleFlush();
  };
  return new Promise((resolve) => {
    const child = spawn(command, args, { cwd, env: withColor(env), stdio: ["inherit", "pipe", "pipe"] });
    const finish = (code, extra = "") => {
      if (settled) return;
      settled = true;
      clearTimeout(flushTimer);
      flushTimer = null;
      if (extra) output += extra;
      writeBuildLog(dev, {
        status: code === 0 ? "ok" : "failed",
        part,
        startedAt,
        finishedAt: new Date().toISOString(),
        exitCode: code,
        output,
      });
      resolve(code);
    };
    child.stdout.on("data", (chunk) => append(chunk, process.stdout));
    child.stderr.on("data", (chunk) => append(chunk, process.stderr));
    child.once("error", (error) => {
      const line = `[dev:next] ${error.message}\n`;
      process.stderr.write(line);
      finish(1, line);
    });
    child.once("close", (code, signal) => finish(code ?? (signal ? 1 : 0)));
    onSpawn?.(child);
  });
}
