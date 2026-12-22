import assert from "node:assert/strict";
import { test } from "node:test";
import { passesQuietly } from "../../../plugins/v3/official/antigravity-approval/src/policy.ts";
import { POSIX, POWERSHELL, readWords, scanCommand } from "../../../plugins/v3/official/antigravity-approval/src/shell.ts";

const ROUNDS = 60_000;
const FOLDER = ["a.json", "ab.json", "-delete", "-ox", "--output=x"];
const VARIABLES = { IFS: " ", X: "q -delete -ox --output=x" };
const WORDS = ["ls", "cat", "echo", "find", "sort", "uniq", "git diff", "git log", "rg", "cd", "make", "rm", ".", "a", "b", "x y", "-delete", "-o", "-ox", "-n", "-la", "--output=x", "-del", "ete", "--out", "put=x", "a*", "-*", "*.json", "$IFS", "${IFS}", "$X", "2>&1", "2>/dev/null"];
const GLUE = ["'", '"', "\\", ";", "|", "||", "&&", "&", "\n", "\r", "\r\n", "\t", "#", ",", "^", "`", "\\;", "\\ ", "'a'", '"b"', ">", "<"];
const FIXED_REDIRECT = /^2>(?:&1|\/dev\/null)(?=[\s;|&]|$)/;

function randomFrom(seed) {
  let state = seed;
  return () => {
    state = (state * 1_664_525 + 1_013_904_223) >>> 0;
    return state / 2 ** 32;
  };
}

function randomCommand(random) {
  const pick = (list) => list[Math.floor(random() * list.length)];
  let command = pick(WORDS.slice(0, 10));
  const pieces = 2 + Math.floor(random() * 7);
  for (let i = 0; i < pieces; i += 1) command += (random() < 0.7 ? " " : "") + (random() < 0.6 ? pick(WORDS) : pick(GLUE));
  if (random() < 0.3) command += " ; cat -delete";
  return command;
}

function filled(word) {
  if (!word.globs || !/[*?]/.test(word.text)) return [word.text];
  const pattern = new RegExp(`^${word.text.replace(/[.+^${}()|[\]\\]/g, "\\$&").replace(/\*/g, ".*").replace(/\?/g, ".")}$`);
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
    else if (/[;|&\n]/.test(ch) || rest.startsWith("\r\n")) out.endCommand();
    else {
      out.current().text += ch;
      if (/[*?]/.test(ch)) out.current().globs = true;
    }
  }
  return quote ? null : out.finish();
}

function readAsPowerShell(command) {
  const out = collector();
  let quote = "";
  for (let i = 0; i < command.length; i += 1) {
    const ch = command[i];
    if (quote) {
      if (ch === quote && command[i + 1] === quote) {
        out.current().text += ch;
        i += 1;
      } else if (ch === quote) quote = "";
      else if (ch === "`" && quote === '"') return null;
      else out.current().text += ch;
      continue;
    }
    const redirect = out.started() ? null : FIXED_REDIRECT.exec(command.slice(i));
    if (redirect) i += redirect[0].length - 1;
    else if (/[<>`]/.test(ch)) return null;
    else if (ch === "'" || ch === '"') {
      out.current();
      quote = ch;
    } else if (ch === "#" && !out.started()) i += /^[^\r\n]*/.exec(command.slice(i))[0].length - 1;
    else if (/[ \t,]/.test(ch)) out.endWord();
    else if (/[;|&\r\n]/.test(ch)) out.endCommand();
    else out.current().text += ch;
  }
  return quote ? null : out.finish();
}

function readAsCmd(command) {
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
      out.current().text += command[i] ?? "";
    } else if (/[<>]/.test(ch)) return null;
    else if (/[ \t]/.test(ch)) out.endWord();
    else if (/[|&]/.test(ch)) out.endCommand();
    else if (ch !== "\r") out.current().text += ch;
  }
  return out.finish();
}

function changesSomething([program = "", ...args]) {
  if (program === "make" || program === "rm") return true;
  if (program === "find") return args.includes("-delete");
  if (program === "sort") return args.some((arg) => /^-\w*o/.test(arg));
  if (program === "uniq") return args.filter((arg) => !arg.startsWith("-")).length > 1;
  return program === "git" && args.some((arg) => arg.startsWith("--output"));
}

const plain = (commands) => commands.filter((words) => words.length > 0).map((words) => words.map((word) => word.replace(/['"]/g, "")));

function splitsAlike(command, platform, shell, commands) {
  const rules = { posix: POSIX, powershell: POWERSHELL }[shell];
  if (!rules || /[$*?#]/.test(command)) return true;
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
        if (commands === null || commands.some(changesSomething) || !splitsAlike(command, platform, shell, commands)) wrong.push({ platform, shell, command });
      }
    }
  }
  assert.deepEqual(wrong.slice(0, 12), []);
  assert.ok(quiet.darwin > 1000 && quiet.win32 > 500, JSON.stringify(quiet));
});
