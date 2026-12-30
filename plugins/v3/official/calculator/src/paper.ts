import { tryEvaluate } from "./expr.ts";

export interface PaperLine {
  expr: string;
  value: number | null;
}

export function evaluatePaper(paper: string): PaperLine[] {
  let ans: number | null = null;
  const lines: PaperLine[] = [];
  for (const raw of paper.split("\n")) {
    const expr = raw.trim().replace(/\s*[=＝]$/, "");
    const result: number | null = expr ? tryEvaluate(expr, ans === null ? {} : { ans }) : null;
    const value: number | null = result !== null && Number.isFinite(result) ? result : null;
    if (value !== null) ans = value;
    lines.push({ expr, value });
  }
  return lines;
}
