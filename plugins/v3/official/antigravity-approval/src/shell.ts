export interface CommandPart {
  text: string;
  piped: boolean;
}

export interface CommandScan {
  parts: CommandPart[];
  unsafe: boolean;
}

export interface Token {
  text: string;
  open: boolean;
  expands: boolean;
}

export interface Words {
  tokens: Token[];
  odd: boolean;
}

export type BackslashRule = "escape" | "literal";

type Quote = "'" | '"' | null;

const LOOKALIKE_QUOTES = /[\u2018-\u201f]/;
const STRANGE_BLANKS = /[^\S \t\r\n]/;
const COMMENT_SURPRISES = /['"`$;&|<>()\\{}]/;
const LONG_DASH = /(?:^|\s)[\u2010-\u2015\u2212]/;
const REFLOG_BRACES = /^@\{[\w.-]+\}/;
const PLAIN_VARIABLE = /^\$\{[A-Za-z_]\w*\}/;
const ODD_VARIABLE = /^\$(?:\{|\[|[A-Za-z_]\w*\[)/;
const VARIABLE = /^\$[\w@*#?!$=~^+-]/;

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

export function scanCommand(command: string, platform: string = process.platform): CommandScan {
  const parts: CommandPart[] = [];
  let current = "";
  let quote: Quote = null;
  let piped = false;
  let unsafe = hasControlCharacter(command) || (platform === "win32" && (LOOKALIKE_QUOTES.test(command) || LONG_DASH.test(command)));
  const flush = (pipes: boolean) => {
    const text = current.trim();
    current = "";
    if (text) parts.push({ text, piped });
    if (pipes) piped = true;
    else if (text && !text.startsWith("#")) piped = false;
  };
  for (let i = 0; i < command.length; i += 1) {
    const ch = command[i];
    const next = command[i + 1] ?? "";
    if (quote === "'") {
      if (ch === "'") quote = null;
      current += ch;
      continue;
    }
    if (quote === '"') {
      if (ch === "`" || (ch === "$" && next === "(")) unsafe = true;
      if (ch === "\\" && /["\\$`\r\n]/.test(next)) {
        if (/["`\r\n]/.test(next) || (next === "$" && command[i + 2] === "(")) unsafe = true;
        current += ch + next;
        i += 1;
        continue;
      }
      if (ch === '"') quote = null;
      current += ch;
      continue;
    }
    if (ch === "'" || ch === '"') {
      if (/[\\$@]/.test(command[i - 1] ?? "")) unsafe = true;
      quote = ch;
      current += ch;
      continue;
    }
    if (STRANGE_BLANKS.test(ch)) unsafe = true;
    if (ch === "#" && startsWord(command, i) && COMMENT_SURPRISES.test(/^[^\r\n]*/.exec(command.slice(i))?.[0] ?? "")) unsafe = true;
    if (ch === "\\" && /[\r\n]/.test(next)) unsafe = true;
    if (ch === "-" && startsWord(command, i) && command.startsWith("--%", i)) unsafe = true;
    if (ch === "(" && !opensFindGroup(command, i)) unsafe = true;
    if (ch === "<" || ch === ">" || ch === "`" || (ch === "$" && next === "(")) unsafe = true;
    if (ch === "\r" || ch === "\n" || ch === ";") {
      flush(false);
      continue;
    }
    if ((ch === "&" && next === "&") || (ch === "|" && next === "|")) {
      flush(false);
      i += 1;
      continue;
    }
    if (ch === "|") {
      flush(true);
      continue;
    }
    if (ch === "&") unsafe = true;
    current += ch;
  }
  flush(false);
  if (quote !== null) unsafe = true;
  return { parts, unsafe };
}

export function readWords(part: string, backslash: BackslashRule): Words {
  const tokens: Token[] = [];
  let quote: Quote = null;
  let token: Token | null = null;
  let odd = false;
  const word = (): Token => (token ??= { text: "", open: false, expands: false });
  const expansion = (at: number, current: Token) => {
    const rest = part.slice(at);
    if (ODD_VARIABLE.test(rest) && !PLAIN_VARIABLE.test(rest)) odd = true;
    if (!VARIABLE.test(rest) && !ODD_VARIABLE.test(rest)) return;
    current.expands = true;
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
      if (backslash === "escape" && ch === "\\" && /["\\$`]/.test(next)) {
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
    if (/\s/.test(ch)) {
      if (token) tokens.push(token);
      token = null;
      continue;
    }
    const current = word();
    if (ch === "'" || ch === '"') {
      quote = ch;
    } else if (ch === "\\" && backslash === "escape") {
      current.text += next;
      i += 1;
    } else {
      const allowed: string | undefined = (REFLOG_BRACES.exec(part.slice(i)) ?? PLAIN_VARIABLE.exec(part.slice(i)))?.[0];
      if (ch === "$") expansion(i, current);
      else if (ch === "{" || ch === "}") odd = true;
      else if (/[*?[]/.test(ch) && current.text === "") current.open = true;
      current.text += allowed ?? ch;
      if (allowed) i += allowed.length - 1;
    }
  }
  if (token) tokens.push(token);
  return { tokens, odd };
}

export function readings(part: string): Words[] {
  const escaped = readWords(part, "escape");
  return part.includes("\\") ? [escaped, readWords(part, "literal")] : [escaped];
}
