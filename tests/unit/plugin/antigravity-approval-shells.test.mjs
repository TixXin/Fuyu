import assert from "node:assert/strict";
import { test } from "node:test";
import { passesQuietly } from "../../../plugins/v3/official/antigravity-approval/src/policy.ts";
import { POSIX, POWERSHELL, readWords, scanCommand } from "../../../plugins/v3/official/antigravity-approval/src/shell.ts";

const ROUNDS = 60_000;
const FOLDER = ["a.json", "ab.json", "-delete", "-ox", "--output=x"];
const CMD_VARIABLES = { cd: "a&rm b", "=c:": "a&rm b", cmdcmdline: "\"&rm\" b" };
const SELF_FILLING = new Set(["find", "sort", "uniq", "sed", "tree"]);
const VARIABLES = { IFS: " ", X: "q -delete -ox --output=x" };
const PROGRAMS = [
  "ls", "cat", "echo", "find", "sort", "uniq", "git diff", "git log", "rg", "cd", "sed", "sed -n 1p", "jq", "jq .", "test", "command -v", "gh pr view", "gh pr list", "tree",
  "git branch", "git branch --list", "git tag -l", "git tag", "git stash", "git stash list", "git config --get", "git reflog", "git worktree list", "git grep",
];
const WORDS = [
  ...PROGRAMS, "make", "rm", "-D", "-d", "-i", "-e", "-f", "-w", "-l", "-v", "-O", "/o", "--list", "--web", "--ext-diff", "--pre=x", "-exec", "list", "drop", "expire", "env", "1p", "1wx", "%cd%", "%CmdCmdLine%", "%=C:%", "%h", "-[o]*",

   ".", "a", "b", "x y", "-delete", "-o", "-ox", "-n", "-la", "--output=x", "-del", "ete", "--out", "put=x", "a*", "-*", "*.json", "$IFS", "${IFS}", "$X", "2>&1", "2>/dev/null",
];
const GLUE = ["'", '"', "\\", ";", "|", "||", "&&", "&", "\n", "\r", "\r\n", "\t", "#", ",", "^", "`", "\\;", "\\ ", "'a'", '"b"', "'a'-delete", '"b"--output=x', '"b"/o', 'a"b"', '""', ">", "<"];
const FIXED_REDIRECT = /^2>(?:&1|\/dev\/null)(?:\r(?=\n)|(?=[\s;|&]|$))/;

function randomFrom(seed) {
  let state = seed;
  return () => {
    state = (state * 1_664_525 + 1_013_904_223) >>> 0;
    return state / 2 ** 32;
  };
}

function randomCommand(random) {
  const pick = (list) => list[Math.floor(random() * list.length)];
  let command = pick(PROGRAMS);
  const pieces = 2 + Math.floor(random() * 7);
  for (let i = 0; i < pieces; i += 1) command += (random() < 0.7 ? " " : "") + (random() < 0.6 ? pick(WORDS) : pick(GLUE));
  if (random() < 0.3) command += " ; cat -delete";
  return command;
}

function filled(word) {
  if (!word.globs || !/[*?[]/.test(word.text)) return [word.text];
  const pattern = new RegExp(`^${word.text.replace(/[.+^${}()|[\]\\]/g, "\\$&").replace(/\*/g, ".*").replace(/\?/g, ".").replace(/\\\[(\w)\\\]/g, "[$1]")}$`);
  const names = FOLDER.filter((name) => pattern.test(name));
  return names.length > 0 ? names : [word.text];
}

function collector() {
  const commands = [[]];
  let word = null;
  const current = () => (word ??= { text: "", globs: false });
  const endWord = () => {
    if (word) commands.at(-1).push(...filled(word));
    word = null;
  };
  return {
    finish: () => {
      endWord();
      return commands;
    },
    current,
    endWord,
    started: () => word !== null,
    endCommand: () => {
      endWord();
      commands.push([]);
    },
  };
}

function readAsPosix(command) {
  const out = collector();
  let quote = "";
  for (let i = 0; i < command.length; i += 1) {
    const ch = command[i];
    const rest = command.slice(i);
    if (quote === "'") {
      if (ch === "'") quote = "";
      else out.current().text += ch;
      continue;
    }
    if (ch === "`") return null;
    if (ch === "\\" && (quote === "" || /^\\["\\$`\n]/.test(rest))) {
      i += 1;
      if (command[i] !== "\n") out.current().text += command[i] ?? "";
      continue;
    }
    const variable = /^\$(?:\{(\w+)\}|(\w+))/.exec(rest);
    if (variable) {
      const value = VARIABLES[variable[1] ?? variable[2]] ?? "";
      if (quote) out.current().text += value;
      else {
        for (const piece of value.split(/( +)/)) {
          if (/^ +$/.test(piece)) out.endWord();
          else if (piece) out.current().text += piece;
        }
      }
      i += variable[0].length - 1;
      continue;
    }
    if (ch === '"' || (ch === "'" && quote === "")) {
      out.current();
      quote = quote === ch ? "" : ch;
      continue;
    }
    if (quote) {
      out.current().text += ch;
      continue;
    }
    const redirect = out.started() ? null : FIXED_REDIRECT.exec(rest);
    if (redirect) i += redirect[0].length - 1;
    else if (ch === "<" || ch === ">") return null;
    else if (ch === "#" && !out.started()) i += /^[^\n]*/.exec(rest)[0].length - 1;
    else if (ch === " " || ch === "\t") out.endWord();
    else if (/[;|&\n]/.test(ch) ) out.endCommand();
    else {
      out.current().text += ch;
      if (/[*?[]/.test(ch)) out.current().globs = true;
    }
  }
  return quote ? null : out.finish();
}

const selfFilled = (commands) => commands.map(([program, ...args]) => (SELF_FILLING.has(program) ? [program, ...args.flatMap((text) => filled({ text, globs: true }))] : [program, ...args].filter((word) => word !== undefined)));

function readAsPowerShell(command) {
  const out = collector();
  let quote = "";
  let leads = false;
  for (let i = 0; i < command.length; i += 1) {
    const ch = command[i];
    if (quote) {
      if (ch === quote && command[i + 1] === quote) return null;
      if (ch === quote) {
        quote = "";
        if (leads) out.endWord();
      }
      else if (ch === "`" && quote === '"') return null;
      else out.current().text += ch;
      continue;
    }
    const redirect = out.started() ? null : FIXED_REDIRECT.exec(command.slice(i));
    if (redirect) i += redirect[0].length - 1;
    else if (/[<>`]/.test(ch)) return null;
    else if (ch === "'" || ch === '"') {
      leads = !out.started();
      out.current();
      quote = ch;
    } else if (ch === "#" && !out.started()) i += /^[^\r\n]*/.exec(command.slice(i))[0].length - 1;
    else if (/[ \t,]/.test(ch)) out.endWord();
    else if (/[;|&\r\n]/.test(ch)) out.endCommand();
    else out.current().text += ch;
  }
  return quote ? null : selfFilled(out.finish());
}

function readAsCmd(given) {
  const command = given.replace(/%(\w+|=\w:)%/g, (all, name) => CMD_VARIABLES[name.toLowerCase()] ?? all);
  const out = collector();
  let quoted = false;
  for (let i = 0; i < command.length; i += 1) {
    const ch = command[i];
    const redirect = quoted || out.started() ? null : FIXED_REDIRECT.exec(command.slice(i));
    if (ch === "\n") {
      quoted = false;
      out.endCommand();
    } else if (ch === '"') {
      out.current();
      quoted = !quoted;
    } else if (quoted) out.current().text += ch;
    else if (redirect) i += redirect[0].length - 1;
    else if (ch === "^") {
      i += 1;
      if (/[ \t]/.test(command[i] ?? "")) out.endWord();
      else out.current().text += command[i] ?? "";
    } else if (/[<>]/.test(ch)) return null;
    else if (/[ \t]/.test(ch)) out.endWord();
    else if (/[|&]/.test(ch)) out.endCommand();
    else if (ch !== "\r") out.current().text += ch;
  }
  return selfFilled(out.finish());
}

const GIT_CHANGES = {
  branch: (args) => args.some((arg) => /^-[dDmM]/.test(arg)) || (!args.includes("--list") && args.some((arg) => !arg.startsWith("-"))),
  tag: (args) => args.includes("-d") || (!args.includes("-l") && !args.includes("--list") && args.some((arg) => !arg.startsWith("-"))),
  stash: (args) => args[0] !== "list" && args[0] !== "show",
  reflog: (args) => args.some((arg) => ["expire", "delete", "drop"].includes(arg)),
  worktree: (args) => args[0] !== "list",
  config: (args) => !args.includes("--get"),
  grep: (args) => args.some((arg) => /^-\w*O/.test(arg)),
};

function sedChanges(args) {
  const scripts = [args.find((arg) => !arg.startsWith("-")) ?? "", ...args.filter((_, at) => /^-\w*e$/.test(args[at - 1] ?? ""))];
  return args.some((arg) => /^-\w*[if]/.test(arg)) || scripts.some((script) => /^\d*[we]/.test(script));
}

function changesSomething(words, platform) {
  const [program = "", ...args] = words.map((word) => word.replace(/[;\r].*$/s, ""));
  if (program === "make" || program === "rm") return true;
  if (program === "find") return args.some((arg) => arg === "-delete" || arg === "-exec");
  if (program === "sort") return args.some((arg) => /^(?:-\w*o|--output)/i.test(arg) || (platform === "win32" && /^\/o/i.test(arg)));
  if (program === "tree") return args.some((arg) => /^-\w*o/.test(arg));
  if (program === "rg") return args.some((arg) => arg.startsWith("--pre"));
  if (program === "sed") return sedChanges(args);
  if (program === "jq") return args.some((arg) => /^-\w*[fL]/.test(arg) || arg === "env");
  if (program === "gh") return !["view", "list"].includes(args[1]) || args.some((arg) => arg === "--web" || /^-\w*w/.test(arg));
  if (program === "uniq") return args.filter((arg, at) => !arg.startsWith("-") && !/^-[fsw]$/.test(args[at - 1] ?? "")).length > 1;
  return program === "git" && (args.some((arg) => arg.startsWith("--output") || arg === "--ext-diff") || (GIT_CHANGES[args[0]]?.(args.slice(1)) ?? false));
}

const plain = (commands) => commands.filter((words) => words.length > 0 && words.join() !== "\r").map((words) => words.map((word) => word.replace(/['"]|\r$/g, "")));

function splitsAlike(command, platform, shell, commands) {
  const rules = { posix: POSIX, powershell: POWERSHELL }[shell];
  if (!rules || /[$*?#[]/.test(command)) return true;
  const ours = scanCommand(command, platform).parts.map((part) => readWords(part.text, rules).tokens.map((token) => token.text));
  return JSON.stringify(plain(ours)) === JSON.stringify(plain(commands));
}

test("whatever passes quietly is split the way every shell that could run it splits it, and changes nothing there", () => {
  const random = randomFrom(20261222);
  const options = { skipReadOnly: true, allowPrefixes: [] };
  const shells = { darwin: { posix: readAsPosix }, win32: { posix: readAsPosix, powershell: readAsPowerShell, cmd: readAsCmd } };
  const quiet = { darwin: 0, win32: 0 };
  const wrong = [];
  for (let round = 0; round < ROUNDS; round += 1) {
    const command = randomCommand(random);
    for (const [platform, readers] of Object.entries(shells)) {
      if (!passesQuietly(command, options, platform)) continue;
      quiet[platform] += 1;
      for (const [shell, read] of Object.entries(readers)) {
        const commands = read(command);
        if (commands === null || commands.some((words) => changesSomething(words, platform)) || !splitsAlike(command, platform, shell, commands)) wrong.push({ platform, shell, command });
      }
    }
  }
  assert.deepEqual(wrong.slice(0, 12), []);
  assert.ok(quiet.darwin > 1000 && quiet.win32 > 500, JSON.stringify(quiet));
});
