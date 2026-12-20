import { parseMarkdown, type MdBlock } from "./parse.ts";

export type CodeFold = { head: string; hidden: number };

export function foldCode(text: string, keep: number): CodeFold {
  const lines = text.replace(/\n+$/, "").split("\n");
  if (lines.length <= keep + 2) return { head: lines.join("\n"), hidden: 0 };
  return { head: lines.slice(0, keep).join("\n"), hidden: lines.length - keep };
}

const WIDE = /[\u1100-\u115f\u2e80-\ua4cf\uac00-\ud7a3\uf900-\ufaff\ufe30-\ufe4f\uff00-\uff60\uffe0-\uffe6]/;

export function textWidth(text: string, fontSize: number): number {
  let width = 0;
  for (const char of text) width += WIDE.test(char) ? fontSize : fontSize * 0.56;
  return width;
}

export function columnWidths(columns: string[][], fontSize: number, min: number, max: number, padding: number): number[] {
  return columns.map((cells) => Math.round(Math.min(max, Math.max(min, Math.max(0, ...cells.map((cell) => textWidth(cell, fontSize))) + padding))));
}

export function hasWideBlock(blocks: readonly MdBlock[]): boolean {
  for (const block of blocks) {
    if (block.kind === "code" || block.kind === "table" || block.kind === "rule") return true;
    if (block.kind === "quote" && hasWideBlock(block.blocks)) return true;
  }
  return false;
}

export function hasWideMarkdown(source: string): boolean {
  return hasWideBlock(parseMarkdown(source));
}
