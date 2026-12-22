const DELIMITERS = "/|#,:@!%+~_=";
const NUMBER_OR_LAST = String.raw`(?:\d+(?:~\d+)?|\$)`;

const pattern = (end: string) => String.raw`(?:\\[^\n]|\[\^?\]?(?:\[:[a-z]+:\]|[^\]\n\[${end}])*\]|[^\\\[\n${end}])*`;
const replacement = (end: string) => String.raw`(?:\\[^\n]|[^\\\n${end}])*`;

const MATCH = String.raw`/${pattern("/")}/I?`;
const ADDRESS = String.raw`(?:(?:${NUMBER_OR_LAST}|${MATCH})(?:\s*,\s*(?:${NUMBER_OR_LAST}|[+~]\d+|${MATCH}))?\s*(?:!\s*)?)?`;
const PRINTS = String.raw`(?:[pdPDnNgGhHxl=]|[qQ]\d*)`;
const substitution = (end: string) => String.raw`s${end}${pattern(end)}${end}${replacement(end)}${end}[gpiIm\d]*`;
const SUBSTITUTES = [...DELIMITERS].map((ch) => substitution(ch === "|" || ch === "+" ? `\\${ch}` : ch)).join("|");
const STEP = new RegExp(String.raw`^\s*${ADDRESS}(?:${PRINTS}|${SUBSTITUTES})[ \t]*(?:[;\n]|$)`);

const QUIET_FLAGS = new Set(["--quiet", "--silent", "--regexp-extended", "--null-data", "--unbuffered", "--posix"]);

function scriptOnlyPrints(script: string): boolean {
  let rest = script;
  if (rest.startsWith("'")) return true;
  if (!rest.trim()) return false;
  while (rest.trim()) {
    const step = STEP.exec(rest)?.[0];
    if (!step) return false;
    rest = rest.slice(step.length);
  }
  return true;
}

export function sedOnlyPrints(args: readonly string[]): boolean {
  const scripts: string[] = [];
  const operands: string[] = [];
  for (let i = 0; i < args.length; i += 1) {
    const arg = args[i];
    if (arg === "--") {
      operands.push(...args.slice(i + 1));
      break;
    }
    if (arg.startsWith("--expression=")) {
      scripts.push(arg.slice("--expression=".length));
    } else if (/^-[nErzu]*e$/.test(arg) || arg === "--expression") {
      i += 1;
      scripts.push(args[i] ?? "");
    } else if (arg.startsWith("-") && arg !== "-") {
      if (!/^-[nErzu]+$/.test(arg) && !QUIET_FLAGS.has(arg)) return false;
    } else {
      operands.push(arg);
    }
  }
  if (scripts.length === 0) scripts.push(operands.shift() ?? "");
  return scripts.every(scriptOnlyPrints);
}
