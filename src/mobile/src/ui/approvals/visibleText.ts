export type Visible = { text: string; changed: boolean };

const HIDDEN = /[\u0000-\u0008\u000B-\u001F\u007F-\u009F\u00AD\u034F\u061C\u115F\u1160\u17B4\u17B5\u180B-\u180F\u200B-\u200F\u202A-\u202E\u2028\u2029\u2060-\u206F\u3164\uFE00-\uFE0E\uFEFF\uFFA0\uFFF9-\uFFFB\u{E0000}-\u{E007F}\u{E0100}-\u{E01EF}]/gu;
const SPACE = "[ \\t\\u00A0\\u2000-\\u200A\\u202F\\u205F\\u3000]";
const INNER_RUN = new RegExp(`(\\S)(${SPACE}{8,})`, "gu");
const LEAD_RUN = new RegExp(`^${SPACE}{32,}`, "u");
const BLANK = new RegExp(`^${SPACE}*$`, "u");
const BLANK_RUN = 3;

function codePoint(char: string): string {
  return `⟦U+${(char.codePointAt(0) ?? 0).toString(16).toUpperCase().padStart(4, "0")}⟧`;
}

function markLine(line: string): string {
  return line
    .replace(LEAD_RUN, (run) => `⟦␠×${run.length}⟧`)
    .replace(INNER_RUN, (_, before: string, run: string) => `${before}⟦␠×${run.length}⟧`)
    .replace(HIDDEN, codePoint);
}

export function visible(raw: string): Visible {
  const lines = raw.split("\n");
  const out: string[] = [];
  let index = 0;
  while (index < lines.length) {
    let end = index;
    while (end < lines.length && BLANK.test(lines[end])) end += 1;
    const run = end - index;
    if (run >= BLANK_RUN) {
      out.push(`⟦⏎×${run}⟧`);
      index = end;
      continue;
    }
    if (run > 0) {
      for (let at = index; at < end; at += 1) out.push(markLine(lines[at]));
      index = end;
      continue;
    }
    out.push(markLine(lines[index]));
    index += 1;
  }
  const text = out.join("\n");
  return { text, changed: text !== raw };
}
