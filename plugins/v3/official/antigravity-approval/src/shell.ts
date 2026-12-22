export interface CommandPart {
  text: string;
  piped: boolean;
}

export interface CommandScan {
  parts: CommandPart[];
  joined: CommandPart[];
  unsafe: boolean;
}

export interface Token {
  text: string;
  open: boolean;
  expands: boolean;
  splits: boolean;
  globs: boolean;
  notes: boolean;
}

export interface Words {
  tokens: Token[];
  odd: boolean;
}

export interface ShellRules {
  backslashEscapes: boolean;
  singleQuotes: boolean;
  commaSplits: boolean;
  expands: boolean;
  caretEscapes: boolean;
}

export const POSIX: ShellRules = { backslashEscapes: true, singleQuotes: true, commaSplits: false, expands: true, caretEscapes: false };
export const POWERSHELL: ShellRules = { ...POSIX, backslashEscapes: false, commaSplits: true };
export const CMD: ShellRules = { backslashEscapes: false, singleQuotes: false, commaSplits: false, expands: false, caretEscapes: true };
const PLAIN_BACKSLASH: ShellRules = { ...POSIX, backslashEscapes: false };

type Quote = "'" | '"' | null;

const LOOKALIKE_QUOTES = /[\u2018-\u201f]/;
const STRANGE_BLANKS = /[^\S \t\r\n]/;
const COMMENT_SURPRISES = /['"`$;&|<>()\\{}]/;
const LONG_DASH = /(?:^|\s)[\u2010-\u2015\u2212]/;
const REFLOG_BRACES = /^@\{[\w.-]+\}/;
const PLAIN_VARIABLE = /^\$\{[A-Za-z_]\w*\}/;
const ODD_VARIABLE = /^\$(?:\{|\[|[A-Za-z_]\w*\[)/;
const VARIABLE = /^\$[\w@*#?!$=~^+-]/;
const FOLDER_VARIABLE = /^\$(?:HOME|PWD|\{HOME\}|\{PWD\})(?=[/"])/;
const ERRORS_TO_OUTPUT = /^2>&1(?=[\s;|&]|$)/;
const ERRORS_DROPPED = /^2>\/dev\/null(?=[\s;|&]|$)/;
const HISTORY = /^![^\s=("]/;
const CMD_VARIABLE = /%(?:[A-Za-z_][\w() ]*:[^%]*|[A-Za-z_][^\s%:"'&|<>]+|=[^%\s]*)%/;
const AFTER_QUOTE = /^[\s;|&]?$/;
const CMD_CARET = /^\^[&|<>"\r\n]/;

function hasControlCharacter(command: string): boolean {
  for (let i = 0; i < command.length; i += 1) {
    const code = command.charCodeAt(i);
    if ((code < 32 && code !== 9 && code !== 10 && code !== 13) || code === 127) return true;
  }
  return false;
}

function opensFindGroup(command: string, at: number): boolean {
  return command[at - 1] === "\\" && command[at - 2] !== "\\" && /^\s+-/.test(command.slice(at + 1));
}

function startsWord(command: string, at: number): boolean {
  return at === 0 || /[\s;&|]/.test(command[at - 1]);
}

function harmlessRedirect(command: string, at: number, platform: string): string | null {
  if (at === 0 || !/[ \t]/.test(command[at - 1]) || command[at - 2] === "\\" || (platform === "win32" && command[at - 2] === "^")) return null;
  const rest = command.slice(at);
  return (ERRORS_TO_OUTPUT.exec(rest) ?? (platform === "win32" ? null : ERRORS_DROPPED.exec(rest)))?.[0] ?? null;
}

export function scanCommand(command: string, platform: string = process.platform): CommandScan {
  const windows = platform === "win32";
  const parts: CommandPart[] = [];
  const joined: CommandPart[] = [];
  let run: (CommandPart & { semicolons: boolean }) | null = null;
  let current = "";
  let quote: Quote = null;
  let piped = false;
  let unsafe = hasControlCharacter(command) || (windows && (LOOKALIKE_QUOTES.test(command) || LONG_DASH.test(command) || CMD_VARIABLE.test(command))) || (!windows && command.includes("\r"));
  const flush = (separator: "|" | ";" | "") => {
    const text = /\\\s+$/.test(current) ? current.trimStart() : current.trim();
    current = "";
    if (text) parts.push({ text, piped });
    if (windows && (text || run)) {
      run ??= { text: "", piped, semicolons: false };
      run.text += separator === ";" ? `${text} ; ` : text;
      run.semicolons ||= separator === ";";
      if (separator !== ";") {
        if (run.semicolons) joined.push({ text: run.text, piped: run.piped });
        run = null;
      }
    }
    if (separator === "|") piped = true;
    else if (text && !text.startsWith("#")) piped = false;
  };
  for (let i = 0; i < command.length; i += 1) {
    const ch = command[i];
    const next = command[i + 1] ?? "";
    if (quote !== null && windows && /[\r\n]/.test(ch)) unsafe = true;
    if (quote === "'") {
      if (ch === "\\" && next === "'") unsafe = true;
      if (windows && (/[&|<>"]/.test(ch) || CMD_CARET.test(command.slice(i)))) unsafe = true;
      if (ch === "'") {
        quote = null;
        if (windows && !AFTER_QUOTE.test(next)) unsafe = true;
      }
      current += ch;
      continue;
    }
    if (ch === "!" && !windows && (command[i - 1] !== "\\" || command[i - 2] === "\\") && HISTORY.test(command.slice(i))) unsafe = true;
    if (quote === '"') {
      if (ch === "`" || (ch === "$" && next === "(")) unsafe = true;
      if (ch === "\\" && /["\\$`\r\n]/.test(next)) {
        if (/["`\r\n]/.test(next) || (next === "$" && command[i + 2] === "(")) unsafe = true;
        current += ch + next;
        i += 1;
        continue;
      }
      if (ch === '"') {
        quote = null;
        if (windows && !AFTER_QUOTE.test(next)) unsafe = true;
      }
      current += ch;
      continue;
    }
    if (ch === "'" || ch === '"') {
      if (/[\\$@]/.test(command[i - 1] ?? "")) unsafe = true;
      quote = ch;
      current += ch;
      continue;
    }
    const redirect = ch === "2" ? harmlessRedirect(command, i, platform) : null;
    if (redirect) {
      i += redirect.length - 1;
      continue;
    }
    if (STRANGE_BLANKS.test(ch) || (ch === "\r" && (next !== "\n" || /[ \t]/.test(command[i - 1] ?? "")))) unsafe = true;
    if (ch === "#" && startsWord(command, i) && COMMENT_SURPRISES.test(/^[^\r\n]*/.exec(command.slice(i))?.[0] ?? "")) unsafe = true;
    if (ch === "\\" && (next === "" || /[\r\n;|&<>]/.test(next))) unsafe = true;
    if (windows && CMD_CARET.test(command.slice(i))) unsafe = true;
    if (ch === "-" && startsWord(command, i) && command.startsWith("--%", i)) unsafe = true;
    if (ch === "(" && !opensFindGroup(command, i)) unsafe = true;
    if (ch === "<" || ch === ">" || ch === "`" || (ch === "$" && next === "(")) unsafe = true;
    if (ch === "\r" || ch === "\n" || ch === ";") {
      flush(ch === ";" ? ";" : "");
      continue;
    }
    if ((ch === "&" && next === "&") || (ch === "|" && next === "|")) {
      flush("");
      i += 1;
      continue;
    }
    if (ch === "|") {
      flush("|");
      continue;
    }
    if (ch === "&") unsafe = true;
    current += ch;
  }
  flush("");
  if (quote !== null) unsafe = true;
  return { parts, joined, unsafe };
}

export function readWords(part: string, rules: ShellRules): Words {
  const tokens: Token[] = [];
  let quote: Quote = null;
  let token: Token | null = null;
  let odd = false;
  const word = (): Token => (token ??= { text: "", open: false, expands: false, splits: false, globs: false, notes: false });
  const expansion = (at: number, current: Token) => {
    if (!rules.expands) return;
    const rest = part.slice(at);
    if (ODD_VARIABLE.test(rest) && !PLAIN_VARIABLE.test(rest)) odd = true;
    if (!VARIABLE.test(rest) && !ODD_VARIABLE.test(rest)) return;
    current.expands = true;
    if (quote === null) current.splits = true;
    else if (FOLDER_VARIABLE.test(rest)) return;
    if (current.text === "" || current.text.startsWith("-")) current.open = true;
  };
  for (let i = 0; i < part.length; i += 1) {
    const ch = part[i];
    const next = part[i + 1] ?? "";
    if (quote === "'") {
      if (ch === "'") quote = null;
      else word().text += ch;
      continue;
    }
    if (quote === '"') {
      if (rules.backslashEscapes && ch === "\\" && /["\\$`]/.test(next)) {
        word().text += next;
        i += 1;
      } else if (ch === '"') {
        quote = null;
      } else {
        if (ch === "$") expansion(i, word());
        word().text += ch;
      }
      continue;
    }
    if (/\s/.test(ch) || (ch === "," && rules.commaSplits)) {
      if (token) tokens.push(token);
      token = null;
      continue;
    }
    if (ch === "^" && rules.caretEscapes) {
      if (next !== "^") continue;
      i += 1;
    }
    const starts = token === null;
    const current = word();
    if (ch === "#" && starts) current.notes = true;
    if ((ch === "'" && rules.singleQuotes) || ch === '"') {
      quote = ch;
    } else if (ch === "\\" && rules.backslashEscapes) {
      current.text += next;
      i += 1;
    } else {
      const allowed: string | undefined = (REFLOG_BRACES.exec(part.slice(i)) ?? PLAIN_VARIABLE.exec(part.slice(i)))?.[0];
      if (ch === "$") expansion(i, current);
      else if ((ch === "{" || ch === "}") && rules.expands) odd = true;
      else if (/[*?]/.test(ch) || (ch === "[" && next && !/\s/.test(next))) {
        current.globs = rules.expands;
        if (rules.expands && /^-?$/.test(current.text.slice(0, 1))) current.open = true;
      }
      current.text += allowed ?? ch;
      if (allowed) i += allowed.length - 1;
    }
  }
  if (token) tokens.push(token);
  return { tokens, odd };
}

export function readings(part: string, platform: string): Words[] {
  if (platform === "win32") return [POSIX, POWERSHELL, CMD].map((rules) => readWords(part, rules));
  return (part.includes("\\") ? [POSIX, PLAIN_BACKSLASH] : [POSIX]).map((rules) => readWords(part, rules));
}
