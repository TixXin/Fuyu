type Token =
  | { kind: "num"; value: number }
  | { kind: "op"; value: string }
  | { kind: "name"; value: string }
  | { kind: "lparen" }
  | { kind: "rparen" }
  | { kind: "comma" };

export class ExprError extends Error {}

const settle = (value: number, scale: number) => (Math.abs(value) <= scale * 4 * Number.EPSILON ? 0 : value);
const sine = (deg: number) => settle(Math.sin((deg * Math.PI) / 180), 1);
const cosine = (deg: number) => settle(Math.cos((deg * Math.PI) / 180), 1);

const FUNCTIONS: Record<string, (...args: number[]) => number> = {
  sqrt: Math.sqrt,
  cbrt: Math.cbrt,
  abs: Math.abs,
  ln: Math.log,
  log: (value: number, base?: number) => (base === undefined ? Math.log10(value) : Math.log(value) / Math.log(base)),
  lg: Math.log10,
  log2: Math.log2,
  exp: Math.exp,
  sin: sine,
  cos: cosine,
  tan: (deg: number) => sine(deg) / cosine(deg) + 0,
  asin: (value: number) => (Math.asin(value) * 180) / Math.PI,
  acos: (value: number) => (Math.acos(value) * 180) / Math.PI,
  atan: (value: number) => (Math.atan(value) * 180) / Math.PI,
  round: (value: number, digits = 0) => Math.round(value * 10 ** digits) / 10 ** digits,
  floor: Math.floor,
  ceil: Math.ceil,
  min: Math.min,
  max: Math.max,
};

const CONSTANTS: Record<string, number> = { pi: Math.PI, π: Math.PI, e: Math.E };

const NORMALIZE: [RegExp, string][] = [
  [/[×＊✕·]/g, "*"],
  [/(?<=[\d)%!π]|\bans|\bpi)\s*x\s*(?=[\d.(√a-zπ])/gi, "*"],
  [/[÷／]/g, "/"],
  [/[＋]/g, "+"],
  [/[－−—]/g, "-"],
  [/（/g, "("],
  [/）/g, ")"],
  [/，/g, ","],
  [/。/g, "."],
  [/\*\*/g, "^"],
  [/√/g, "sqrt "],
];

function tokenize(input: string): Token[] {
  let text = input;
  for (const [pattern, replacement] of NORMALIZE) text = text.replace(pattern, replacement);
  const tokens: Token[] = [];
  const calls: boolean[] = [];
  let index = 0;
  while (index < text.length) {
    const char = text[index];
    if (/\s/.test(char)) {
      index += 1;
      continue;
    }
    const rest = text.slice(index);
    const grouped = calls.at(-1) ? null : /^\d{1,3}(?:,\d{3})+(?!\d)(?:\.\d*)?(?:e[+-]?\d+)?/i.exec(rest);
    const number = grouped ?? /^(\d[\d_]*\.?\d*|\.\d+)(e[+-]?\d+)?/i.exec(rest);
    if (number) {
      if (tokens.at(-1)?.kind === "num") throw new ExprError("two numbers in a row");
      tokens.push({ kind: "num", value: Number(number[0].replace(/[_,]/g, "")) });
      index += number[0].length;
      continue;
    }
    const name = /^[a-zπ][a-z0-9]*/i.exec(rest);
    if (name) {
      tokens.push({ kind: "name", value: name[0].toLowerCase() });
      index += name[0].length;
      continue;
    }
    if ("+-*/^%!".includes(char)) tokens.push({ kind: "op", value: char });
    else if (char === "(") {
      calls.push(tokens.at(-1)?.kind === "name");
      tokens.push({ kind: "lparen" });
    } else if (char === ")") {
      calls.pop();
      tokens.push({ kind: "rparen" });
    }
    else if (char === ",") tokens.push({ kind: "comma" });
    else throw new ExprError(`unexpected "${char}"`);
    index += 1;
  }
  return tokens;
}

function factorial(value: number): number {
  if (!Number.isInteger(value) || value < 0) throw new ExprError("factorial needs a whole number");
  if (value > 170) return Infinity;
  let result = 1;
  for (let n = 2; n <= value; n += 1) result *= n;
  return result;
}

class Parser {
  private index = 0;
  private readonly tokens: Token[];
  private readonly vars: Record<string, number>;

  constructor(tokens: Token[], vars: Record<string, number>) {
    this.tokens = tokens;
    this.vars = vars;
  }

  parse(): number {
    if (this.tokens.length === 0) throw new ExprError("empty");
    const value = this.expression();
    if (this.index < this.tokens.length) throw new ExprError("unexpected token");
    return value;
  }

  private peek(): Token | undefined {
    return this.tokens[this.index];
  }

  private isOp(value: string): boolean {
    const token = this.peek();
    return token?.kind === "op" && token.value === value;
  }

  private expression(): number {
    let value = this.term();
    while (this.isOp("+") || this.isOp("-")) {
      const op = (this.tokens[this.index++] as { value: string }).value;
      const start = this.index;
      const right = this.term();
      const share = this.isBarePercent(start) ? value * right : right;
      value = settle(op === "+" ? value + share : value - share, Math.max(Math.abs(value), Math.abs(share)));
    }
    return value;
  }

  private isBarePercent(start: number): boolean {
    const slice = this.tokens.slice(start, this.index);
    const last = slice[slice.length - 1];
    if (last?.kind !== "op" || last.value !== "%") return false;
    return slice.slice(0, -1).every((token) => token.kind === "num" || token.kind === "lparen" || token.kind === "rparen" || (token.kind === "op" && token.value !== "%"));
  }

  private startsFactor(): boolean {
    const token = this.peek();
    return token?.kind === "num" || token?.kind === "name" || token?.kind === "lparen";
  }

  private term(): number {
    let value = this.unary();
    for (;;) {
      if (this.isOp("*") || this.isOp("/")) {
        const op = (this.tokens[this.index++] as { value: string }).value;
        const right = this.unary();
        value = op === "*" ? value * right : value / right;
      } else if (this.startsFactor()) {
        value *= this.unary();
      } else {
        return value;
      }
    }
  }

  private unary(): number {
    if (this.isOp("-")) {
      this.index += 1;
      return -this.unary();
    }
    if (this.isOp("+")) {
      this.index += 1;
      return this.unary();
    }
    return this.power();
  }

  private power(): number {
    const base = this.postfix();
    if (this.isOp("^")) {
      this.index += 1;
      return base ** this.unary();
    }
    return base;
  }

  private postfix(): number {
    let value = this.primary();
    for (;;) {
      if (this.isOp("%")) {
        this.index += 1;
        value /= 100;
      } else if (this.isOp("!")) {
        this.index += 1;
        value = factorial(value);
      } else {
        return value;
      }
    }
  }

  private expect(kind: "rparen") {
    if (this.peek()?.kind !== kind) throw new ExprError("missing )");
    this.index += 1;
  }

  private primary(): number {
    const token = this.peek();
    if (!token) throw new ExprError("incomplete");
    this.index += 1;
    if (token.kind === "num") return token.value;
    if (token.kind === "lparen") {
      const value = this.expression();
      if (this.peek()) this.expect("rparen");
      return value;
    }
    if (token.kind === "name") {
      if (token.value in this.vars) return this.vars[token.value];
      if (token.value in CONSTANTS) return CONSTANTS[token.value];
      const fn = FUNCTIONS[token.value];
      if (!fn) throw new ExprError(`unknown "${token.value}"`);
      if (this.peek()?.kind !== "lparen") return fn(this.power());
      this.index += 1;
      const args = [this.expression()];
      while (this.peek()?.kind === "comma") {
        this.index += 1;
        args.push(this.expression());
      }
      if (this.peek()) this.expect("rparen");
      return fn(...args);
    }
    throw new ExprError("unexpected token");
  }
}

export function evaluate(input: string, vars: Record<string, number> = {}): number {
  return new Parser(tokenize(input), vars).parse();
}

export function tryEvaluate(input: string, vars: Record<string, number> = {}): number | null {
  try {
    const value = evaluate(input, vars);
    return Number.isNaN(value) ? null : value;
  } catch {
    return null;
  }
}
