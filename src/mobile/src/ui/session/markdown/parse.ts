export type Inline =
  | { kind: "text"; text: string }
  | { kind: "strong"; children: Inline[] }
  | { kind: "em"; children: Inline[] }
  | { kind: "strike"; children: Inline[] }
  | { kind: "code"; text: string }
  | { kind: "link"; href: string; children: Inline[] };

export type ListItem = { depth: number; marker: string; task?: boolean; inline: Inline[] };

export type MdBlock =
  | { kind: "heading"; level: number; inline: Inline[] }
  | { kind: "paragraph"; inline: Inline[] }
  | { kind: "list"; ordered: boolean; items: ListItem[] }
  | { kind: "code"; lang: string; file: string; text: string; open: boolean }
  | { kind: "table"; head: Inline[][]; rows: Inline[][][]; align: ("left" | "center" | "right")[] }
  | { kind: "quote"; blocks: MdBlock[] }
  | { kind: "rule" };

const FENCE = /^ {0,3}(`{3,}|~{3,})\s*([^`]*)$/;
const HEADING = /^ {0,3}(#{1,6})\s+(.*?)\s*#*\s*$/;
const RULE = /^ {0,3}([-*_])(\s*\1){2,}\s*$/;
const BULLET = /^(\s*)([-*+])\s+(.*)$/;
const ORDERED = /^(\s*)(\d{1,9})[.)]\s+(.*)$/;
const QUOTE = /^ {0,3}>\s?(.*)$/;
const TABLE_RULE = /^\s*\|?\s*:?-{1,}:?\s*(\|\s*:?-{1,}:?\s*)*\|?\s*$/;

function splitRow(line: string): string[] {
  let body = line.trim();
  if (body.startsWith("|")) body = body.slice(1);
  if (body.endsWith("|") && !body.endsWith("\\|")) body = body.slice(0, -1);
  const cells: string[] = [];
  let cell = "";
  let inCode = false;
  for (let index = 0; index < body.length; index += 1) {
    const char = body[index];
    if (char === "\\" && body[index + 1] === "|") {
      cell += "|";
      index += 1;
    } else if (char === "`") {
      inCode = !inCode;
      cell += char;
    } else if (char === "|" && !inCode) {
      cells.push(cell.trim());
      cell = "";
    } else cell += char;
  }
  cells.push(cell.trim());
  return cells;
}

function alignOf(cell: string): "left" | "center" | "right" {
  const value = cell.trim();
  if (value.startsWith(":") && value.endsWith(":")) return "center";
  if (value.endsWith(":")) return "right";
  return "left";
}

function fenceInfo(info: string): { lang: string; file: string } {
  const value = info.trim();
  const titled = /title=["']?([^"'\s]+)/.exec(value)?.[1];
  const [head = "", ...rest] = value.replace(/\s*title=["']?[^"'\s]+["']?/, "").split(/\s+/);
  const [lang = "", inner = ""] = head.split(":");
  return { lang: lang.replace(/^\{|\}$/g, "").toLowerCase(), file: titled ?? (inner || rest.join(" ")) };
}

const INLINE_RULES: [RegExp, (match: RegExpExecArray) => Inline][] = [
  [/^`([^`]+)`/, (match) => ({ kind: "code", text: match[1] })],
  [/^\*\*(?=\S)([\s\S]*?\S)\*\*/, (match) => ({ kind: "strong", children: parseInline(match[1]) })],
  [/^__(?=\S)([\s\S]*?\S)__(?!\w)/, (match) => ({ kind: "strong", children: parseInline(match[1]) })],
  [/^~~(?=\S)([\s\S]*?\S)~~/, (match) => ({ kind: "strike", children: parseInline(match[1]) })],
  [/^\*(?=[^\s*])([\s\S]*?[^\s*])\*/, (match) => ({ kind: "em", children: parseInline(match[1]) })],
  [/^_(?=[^\s_])([\s\S]*?[^\s_])_(?!\w)/, (match) => ({ kind: "em", children: parseInline(match[1]) })],
  [/^\[([^\]]+)\]\(([^)\s]+)(?:\s+"[^"]*")?\)/, (match) => ({ kind: "link", href: match[2], children: parseInline(match[1]) })],
  [/^<(https?:\/\/[^>\s]+)>/, (match) => ({ kind: "link", href: match[1], children: [{ kind: "text", text: match[1] }] })],
  [/^https?:\/\/[^\s<>()]+[^\s<>().,;:!?'"]/, (match) => ({ kind: "link", href: match[0], children: [{ kind: "text", text: match[0] }] })],
];

export function parseInline(source: string): Inline[] {
  const out: Inline[] = [];
  let text = "";
  let index = 0;
  const flush = () => {
    if (text) out.push({ kind: "text", text });
    text = "";
  };
  while (index < source.length) {
    const char = source[index];
    if (char === "\\" && index + 1 < source.length && /[\\`*_{}[\]()#+\-.!|~>]/.test(source[index + 1])) {
      text += source[index + 1];
      index += 2;
      continue;
    }
    const wordStart = index === 0 || !/\w/.test(source[index - 1]);
    if ("`*_~[<h".includes(char) && (char !== "_" || wordStart)) {
      const rest = source.slice(index);
      let matched = false;
      for (const [pattern, build] of INLINE_RULES) {
        const match = pattern.exec(rest);
        if (!match) continue;
        flush();
        out.push(build(match));
        index += match[0].length;
        matched = true;
        break;
      }
      if (matched) continue;
    }
    text += char;
    index += 1;
  }
  flush();
  return out;
}

function isBlockStart(line: string): boolean {
  return FENCE.test(line) || HEADING.test(line) || RULE.test(line) || BULLET.test(line) || ORDERED.test(line) || QUOTE.test(line);
}

function listDepth(indent: string, stack: number[]): number {
  const width = indent.replace(/\t/g, "    ").length;
  while (stack.length > 1 && width < stack[stack.length - 1]) stack.pop();
  if (width > stack[stack.length - 1] + 1) stack.push(width);
  return stack.length - 1;
}

export function parseMarkdown(source: string): MdBlock[] {
  const lines = source.replace(/\r\n?/g, "\n").split("\n");
  const blocks: MdBlock[] = [];
  let index = 0;
  while (index < lines.length) {
    const line = lines[index];
    if (!line.trim()) {
      index += 1;
      continue;
    }
    const fence = FENCE.exec(line);
    if (fence) {
      const mark = fence[1];
      const body: string[] = [];
      index += 1;
      let open = true;
      while (index < lines.length) {
        const closing = lines[index].trim();
        if (closing.startsWith(mark[0].repeat(mark.length)) && closing.replace(new RegExp(`^\\${mark[0]}+`), "").trim() === "") {
          open = false;
          index += 1;
          break;
        }
        body.push(lines[index]);
        index += 1;
      }
      blocks.push({ kind: "code", ...fenceInfo(fence[2]), text: body.join("\n"), open });
      continue;
    }
    const heading = HEADING.exec(line);
    if (heading) {
      blocks.push({ kind: "heading", level: heading[1].length, inline: parseInline(heading[2]) });
      index += 1;
      continue;
    }
    if (RULE.test(line)) {
      blocks.push({ kind: "rule" });
      index += 1;
      continue;
    }
    if (QUOTE.test(line)) {
      const inner: string[] = [];
      while (index < lines.length && lines[index].trim() && QUOTE.test(lines[index])) {
        inner.push(QUOTE.exec(lines[index])?.[1] ?? "");
        index += 1;
      }
      blocks.push({ kind: "quote", blocks: parseMarkdown(inner.join("\n")) });
      continue;
    }
    if (line.includes("|") && index + 1 < lines.length && TABLE_RULE.test(lines[index + 1]) && lines[index + 1].includes("-")) {
      const head = splitRow(line);
      const align = splitRow(lines[index + 1]).map(alignOf);
      const rows: Inline[][][] = [];
      index += 2;
      while (index < lines.length && lines[index].trim() && lines[index].includes("|")) {
        const cells = splitRow(lines[index]);
        rows.push(head.map((_, column) => parseInline(cells[column] ?? "")));
        index += 1;
      }
      blocks.push({ kind: "table", head: head.map(parseInline), rows, align: head.map((_, column) => align[column] ?? "left") });
      continue;
    }
    const first = BULLET.exec(line) ?? ORDERED.exec(line);
    if (first) {
      const ordered = ORDERED.test(line) && !BULLET.test(line);
      const items: ListItem[] = [];
      const stack = [first[1].replace(/\t/g, "    ").length];
      while (index < lines.length) {
        const current = lines[index];
        const item = BULLET.exec(current) ?? ORDERED.exec(current);
        if (item) {
          const depth = listDepth(item[1], stack);
          const task = /^\[([ xX])\]\s+/.exec(item[3]);
          const marker = /\d/.test(item[2]) ? `${item[2]}.` : "•";
          items.push({ depth, marker, ...(task ? { task: task[1] !== " " } : {}), inline: parseInline(task ? item[3].slice(task[0].length) : item[3]) });
          index += 1;
          continue;
        }
        if (current.trim() && /^\s{2,}/.test(current) && items.length > 0 && !FENCE.test(current)) {
          const last = items[items.length - 1];
          last.inline = [...last.inline, { kind: "text", text: " " }, ...parseInline(current.trim())];
          index += 1;
          continue;
        }
        if (!current.trim() && index + 1 < lines.length && (BULLET.test(lines[index + 1]) || ORDERED.test(lines[index + 1]))) {
          index += 1;
          continue;
        }
        break;
      }
      blocks.push({ kind: "list", ordered, items });
      continue;
    }
    const para: string[] = [line.trim()];
    index += 1;
    while (index < lines.length && lines[index].trim() && !isBlockStart(lines[index]) && !(lines[index].includes("|") && index + 1 < lines.length && TABLE_RULE.test(lines[index + 1]))) {
      para.push(lines[index].trim());
      index += 1;
    }
    blocks.push({ kind: "paragraph", inline: parseInline(para.join("\n")) });
  }
  return blocks;
}

export function plainText(inline: Inline[]): string {
  return inline.map((item) => ("text" in item ? item.text : plainText(item.children))).join("");
}
