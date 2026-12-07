export type SplitMode = "lines" | "comma" | "tab" | "custom" | "regex";

export const SPLIT_MODES: readonly SplitMode[] = ["lines", "comma", "tab", "custom", "regex"];

export const MAX_SPLIT_PARTS = 200;

export type SplitResult = { parts: string[]; more: number; error: boolean };

function pieces(text: string, mode: SplitMode, pattern: string): string[] | null {
  switch (mode) {
    case "lines":
      return text.split(/\r\n|\r|\n/);
    case "comma":
      return text.split(/[,，、]/);
    case "tab":
      return text.split("\t");
    case "custom":
      return pattern === "" ? [text] : text.split(pattern);
    case "regex": {
      if (pattern === "") return [text];
      try {
        const expression = new RegExp(pattern, "u");
        if (expression.test("")) return null;
        return text.split(expression).filter((part): part is string => typeof part === "string");
      } catch {
        return null;
      }
    }
  }
}

export function splitText(text: string, mode: SplitMode, pattern: string): SplitResult {
  const split = pieces(text, mode, pattern);
  if (split === null) return { parts: [], more: 0, error: true };
  const parts = split.map((part) => part.trim()).filter((part) => part !== "");
  return { parts: parts.slice(0, MAX_SPLIT_PARTS), more: Math.max(0, parts.length - MAX_SPLIT_PARTS), error: false };
}

export function nextSplitMode(mode: SplitMode, back = false): SplitMode {
  const index = SPLIT_MODES.indexOf(mode);
  return SPLIT_MODES[(index + (back ? SPLIT_MODES.length - 1 : 1)) % SPLIT_MODES.length];
}
