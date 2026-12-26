#!/usr/bin/env node
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { lex, shellCommands } from "../gate/shell.mjs";
import { emitHookResult, normalizeHookInput } from "../gate/protocol.mjs";
import { isPluginBuild } from "./queue.mjs";
import { remoteConfig } from "./remote.mjs";

const SHELL_TOOLS = ["Bash", "PowerShell"];
const KEYWORDS = new Set(["do", "then", "else", "elif", "if", "while", "until", "!", "{", "}", "time", "done", "fi"]);
const DECLARE = new Set(["export", "local", "declare", "readonly", "typeset"]);
const WRAPPERS = new Set(["sudo", "env", "command", "nohup", "exec", "nice", "time", "builtin", "noglob", "timeout", "gtimeout", "taskpolicy"]);
const CARGO_HEAVY = new Set(["build", "test", "check", "clippy", "nextest", "run", "bench"]);
const CARGO_VALUE_FLAGS = new Set(["--color", "--config", "-C", "-Z"]);
const PNPM_LOCAL_TESTS = new Set(["test", "check", "lint"]);
const PNPM_VALUE_FLAGS = new Set(["-C", "--dir", "-F", "--filter", "--filter-prod", "--test-pattern", "--changed-files-ignore-pattern", "--reporter", "--loglevel", "--config"]);
const NODE_VALUE_FLAGS = new Set(["-r", "--require", "--import", "--loader", "--experimental-loader", "--env-file", "-C", "--conditions", "--test-name-pattern", "--test-reporter", "--test-reporter-destination", "--test-shard", "--test-concurrency", "--test-timeout"]);
const HEAVY_VALUE_FLAGS = new Set(["--label", "--lane"]);
const ASSIGN = /(?:^|[\s;&])(?:export\s+)?(\w+)=["']?([^\s;&|"']+)/g;
const WORD_ASSIGN = /^([A-Za-z_]\w*)=(.*)$/s;
const SHARED_TARGETS = /(^|[\\/])target[\\/](agents|debug|release)[\\/]?$/;
const TEMP_PATH = /(scratchpad|claude-\d+[\\/]|[\\/]tmp[\\/]|[\\/]Temp[\\/])/i;

const commandName = (word) => (word ?? "").replaceAll("\\", "/").split("/").pop().toLowerCase().replace(/\.(exe|cmd|bat)$/, "");

export function expandVars(text) {
  const vars = new Map([...text.matchAll(ASSIGN)].map((match) => [match[1], match[2]]));
  return text.replace(/\$\{?(\w+)\}?/g, (whole, name) => vars.get(name) ?? whole);
}

function expandWord(word, vars) {
  return word.replace(/\$\{?([A-Za-z_]\w*)\}?/g, (whole, name) => vars.get(name) ?? whole);
}

function unwrap(words, powershell) {
  let rest = words;
  while (rest.length) {
    if (powershell && (rest[0] === "&" || rest[0] === ".")) {
      rest = rest.slice(1);
      continue;
    }
    if (!WRAPPERS.has(commandName(rest[0]))) break;
    rest = rest.slice(1);
    while (rest.length && (rest[0].startsWith("-") || WORD_ASSIGN.test(rest[0]) || /^\d+[smhd]?$/.test(rest[0]))) rest = rest.slice(1);
  }
  return rest;
}

function pnpmSubcommand(words) {
  if (commandName(words[0]) !== "pnpm") return null;
  let i = 1;
  while (i < words.length && words[i].startsWith("-")) {
    const flag = words[i];
    i += PNPM_VALUE_FLAGS.has(flag) && !flag.includes("=") && i + 1 < words.length ? 2 : 1;
  }
  if (words[i] === "run") i += 1;
  if (i >= words.length) return null;
  return { sub: words[i], rest: words.slice(i + 1) };
}

function execRunner(words) {
  const pnpm = pnpmSubcommand(words);
  if (pnpm?.sub === "exec") return pnpm.rest;
  const name = commandName(words[0]);
  if (name === "npx" || name === "bunx" || name === "yarn") {
    let i = 1;
    while (i < words.length && words[i].startsWith("-")) i += 1;
    if (name === "yarn" && (words[i] === "exec" || words[i] === "run")) i += 1;
    return words.slice(i);
  }
  return null;
}

function stripHeavyArgs(words) {
  const split = words.indexOf("--");
  if (split !== -1) return words.slice(split + 1);
  let i = 0;
  while (i < words.length && words[i].startsWith("-")) {
    const flag = words[i];
    i += HEAVY_VALUE_FLAGS.has(flag) && !flag.includes("=") && i + 1 < words.length ? 2 : 1;
  }
  return words.slice(i);
}

function queuedInner(words) {
  const pnpm = pnpmSubcommand(words);
  if (pnpm?.sub === "heavy") return stripHeavyArgs(pnpm.rest);
  const name = commandName(words[0]);
  if (name === "node" || name === "bun" || name === "deno") {
    let i = 1;
    while (i < words.length && words[i].startsWith("-")) {
      const flag = words[i];
      if (flag === "-e" || flag === "--eval" || flag === "-p" || flag === "--print") return null;
      i += NODE_VALUE_FLAGS.has(flag) && !flag.includes("=") && i + 1 < words.length ? 2 : 1;
    }
    if (i < words.length && words[i].replaceAll("\\", "/").endsWith("scripts/heavy/heavy.mjs")) {
      return stripHeavyArgs(words.slice(i + 1));
    }
  }
  return null;
}

function firstNonFlag(words, start = 1) {
  for (let i = start; i < words.length; i += 1) {
    if (!words[i].startsWith("-")) return words[i];
  }
  return null;
}

function isHeavy(words) {
  if (!words.length) return false;
  const name = commandName(words[0]);
  if (name === "cargo") {
    let i = 1;
    if (words[i]?.startsWith("+")) i += 1;
    while (i < words.length && words[i].startsWith("-")) {
      const flag = words[i];
      i += CARGO_VALUE_FLAGS.has(flag) && !flag.includes("=") && i + 1 < words.length ? 2 : 1;
    }
    return i < words.length && CARGO_HEAVY.has(words[i]);
  }
  if (isPluginBuild(words.slice(0, 3))) return true;
  if (name === "tauri") return firstNonFlag(words) === "build";
  const pnpm = pnpmSubcommand(words);
  if (pnpm?.sub === "tauri") return firstNonFlag(pnpm.rest, 0) === "build";
  const inner = execRunner(words);
  return inner ? isHeavy(inner) : false;
}

function isLocalTest(words) {
  if (!words.length) return false;
  const name = commandName(words[0]);
  if (name === "tsc") return true;
  if (name === "node") {
    let i = 1;
    while (i < words.length && words[i].startsWith("-")) {
      const flag = words[i];
      if (flag === "--test") return true;
      if (flag === "-e" || flag === "--eval" || flag === "-p" || flag === "--print") return false;
      i += NODE_VALUE_FLAGS.has(flag) && !flag.includes("=") && i + 1 < words.length ? 2 : 1;
    }
    if (i < words.length) {
      const script = words[i].replaceAll("\\", "/");
      if (script.endsWith("scripts/regression/run-regression.mjs")) return true;
      if (script.endsWith("scripts/regression/test-changed.mjs") && words.slice(i + 1).includes("--plan")) return true;
    }
    return false;
  }
  const pnpm = pnpmSubcommand(words);
  if (pnpm && PNPM_LOCAL_TESTS.has(pnpm.sub)) return true;
  const inner = execRunner(words);
  return inner ? isLocalTest(inner) : false;
}

function nestedShell(words) {
  if (!words.length) return null;
  const name = commandName(words[0]);
  if (name === "bash" || name === "sh" || name === "zsh" || name === "dash") {
    const flag = words.findIndex((word, index) => index > 0 && /^-[a-zA-Z]*c$/.test(word));
    return flag !== -1 && words[flag + 1] ? { code: words[flag + 1], powershell: false } : null;
  }
  if (name === "powershell" || name === "pwsh") {
    if (words.some((word) => /^-(f|file|encodedcommand|e|ec)$/i.test(word))) return null;
    const flag = words.findIndex((word, index) => index > 0 && /^-(c|command)$/i.test(word));
    return flag !== -1 && words[flag + 1] ? { code: words.slice(flag + 1).join(" "), powershell: true } : null;
  }
  if (name === "cmd") {
    const flag = words.findIndex((word) => /^\/[ck]$/i.test(word));
    return flag !== -1 && words[flag + 1] ? { code: words.slice(flag + 1).join(" "), powershell: false } : null;
  }
  return null;
}

function manifestPathInTemp(words) {
  for (let i = 0; i < words.length; i += 1) {
    const word = words[i];
    if (word === "--manifest-path" && words[i + 1] && TEMP_PATH.test(words[i + 1])) return true;
    if (word.startsWith("--manifest-path=") && TEMP_PATH.test(word.slice("--manifest-path=".length))) return true;
  }
  return false;
}

function collectOwnTargets(text, { powershell = false, depth = 0 } = {}, found = []) {
  const vars = new Map();
  let state;
  try {
    state = lex(text, { powershell });
  } catch {
    return found;
  }
  const record = (rawValue) => {
    const dir = expandWord(rawValue, vars);
    if (dir && !SHARED_TARGETS.test(dir.replaceAll("\\", "/"))) found.push(dir);
  };
  for (const raw of state.commands) {
    let words = raw.words.slice();
    while (!powershell && words.length && KEYWORDS.has(words[0])) words.shift();
    if (!words.length) continue;
    if (powershell) {
      if (/^\$env:CARGO_TARGET_DIR$/i.test(words[0]) && words[1] === "=" && words[2]) {
        record(words[2]);
        continue;
      }
      const inline = words[0].match(/^\$env:CARGO_TARGET_DIR=(.+)$/i);
      if (inline) {
        record(inline[1]);
        continue;
      }
    } else {
      if (DECLARE.has(words[0]) && words.slice(1).some((word) => WORD_ASSIGN.test(word))) {
        words.shift();
        while (words.length && words[0].startsWith("-")) words.shift();
      }
      while (words.length && WORD_ASSIGN.test(words[0])) {
        const [, name, value] = words.shift().match(WORD_ASSIGN);
        const expanded = expandWord(value, vars);
        vars.set(name, expanded);
        if (name === "CARGO_TARGET_DIR") record(expanded);
      }
    }
    let idx = 0;
    while (idx < words.length && WRAPPERS.has(commandName(words[idx]))) {
      idx += 1;
      while (idx < words.length && (words[idx].startsWith("-") || WORD_ASSIGN.test(words[idx]) || /^\d+[smhd]?$/.test(words[idx]))) {
        const assign = words[idx].match(WORD_ASSIGN);
        if (assign && assign[1] === "CARGO_TARGET_DIR") record(assign[2]);
        idx += 1;
      }
    }
    if (depth < 3) {
      const nested = nestedShell(words.slice(idx));
      if (nested) collectOwnTargets(nested.code, { powershell: nested.powershell, depth: depth + 1 }, found);
    }
  }
  return found;
}

export function ownTargets(command, { powershell = false } = {}) {
  return collectOwnTargets(String(command ?? ""), { powershell });
}

function inspectCommands(text, { powershell = false, depth = 0 } = {}, summary = { heavy: false, unqueuedHeavy: false, unqueuedLocalTest: false, tempCopy: false }) {
  let commands;
  try {
    commands = shellCommands(text, { powershell });
  } catch {
    return summary;
  }
  for (const command of commands) {
    const words = unwrap(command.words, powershell);
    if (!words.length) continue;
    const queued = queuedInner(words);
    if (queued) {
      const inner = unwrap(queued, powershell);
      if (isHeavy(inner)) {
        summary.heavy = true;
        if (command.cds.some((dir) => TEMP_PATH.test(dir)) || manifestPathInTemp(inner)) summary.tempCopy = true;
      }
      continue;
    }
    const nested = depth < 3 ? nestedShell(words) : null;
    if (nested) {
      inspectCommands(nested.code, { powershell: nested.powershell, depth: depth + 1 }, summary);
      continue;
    }
    if (isHeavy(words)) {
      summary.heavy = true;
      summary.unqueuedHeavy = true;
      if (command.cds.some((dir) => TEMP_PATH.test(dir)) || manifestPathInTemp(words)) summary.tempCopy = true;
    } else if (isLocalTest(words)) {
      summary.unqueuedLocalTest = true;
    }
  }
  return summary;
}

export function heavyGate(command, env = process.env, remote = () => remoteConfig(env, undefined, { tests: true }), { powershell = false } = {}) {
  if (env.FUYU_HEAVY_GATE === "off") return null;
  const text = String(command ?? "");
  const summary = inspectCommands(text, { powershell });
  if (summary.heavy) {
    const own = ownTargets(text, { powershell });
    if (own.length) {
      return `这条命令把 Rust 编译结果放进了自己的目录（${own.join("、")}），会从零编译、和别的会话抢 CPU。改用共用的 src/desktop/tauri/target/agents（新版是 src/fuyu/target/agents 和 src/fuyu/app/target/agents；不写 CARGO_TARGET_DIR 时 pnpm heavy -- cargo … 按 --manifest-path 自己选，pnpm verify 默认也用旧版那个；build:exe 用 target/release），见 docs/architecture/workflow/rust-build.md。`;
    }
    if (summary.tempCopy) {
      return "不要在临时目录里的仓库副本上跑 cargo / tauri build：副本没有 rust-toolchain.toml、编译缓存也用不上，每份都从零编译。在主工作区里用 pnpm heavy -- <命令> 跑，别的会话没提交的改动让检查报错时，在交接里写明哪些失败不是你造成的。";
    }
    if (summary.unqueuedHeavy) {
      return "cargo build/test/check/clippy、fuyu plugin build/dev 和 tauri build 要排队跑：改成 pnpm heavy -- <原来的命令>（这台机器同时最多跑两个重任务，其余的排队，轮到了自动开始）。pnpm build:exe、pnpm verify、pnpm test:regression 已经自带排队，直接用。";
    }
  }
  if (summary.unqueuedLocalTest) {
    const host = remote()?.host;
    if (!host) return null;
    return `这台机器配了远程机器 ${host}，测试和类型检查不在本机跑（node --test、pnpm test / check / lint、tsc 会把 CPU 占满）。提交前用 pnpm test:changed（只在本机挑，整条转到远程跑）；要单独跑某几个，写成 pnpm heavy -- <原来的命令>，路径按仓库根目录写，例如 pnpm heavy -- node --test packages/plugin-base/test/foo.test.mjs、pnpm heavy -- pnpm exec tsc -p tests/tsconfig.json。见 docs/architecture/workflow/rust-build.md。`;
  }
  return null;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  let input;
  try {
    input = JSON.parse(readFileSync(0, "utf8"));
  } catch {
    process.exit(0);
  }
  const normalized = normalizeHookInput(input);
  const message = SHELL_TOOLS.includes(normalized.tool_name)
    ? heavyGate(normalized.command, process.env, () => remoteConfig(process.env, undefined, { tests: true }), { powershell: normalized.powershell })
    : null;
  emitHookResult(input, message);
}
