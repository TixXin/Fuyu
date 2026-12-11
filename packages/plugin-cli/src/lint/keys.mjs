import { isReservedCombo, parseKeyCombo, RESERVED_KEYS } from "@fuyu/plugin-base/protocol";
import { readSources } from "./source.mjs";

const BIND = /\.keys\s*\.\s*bind\s*\(\s*(["'`])((?:\\.|(?!\1)[^\\])*)\1/g;

export function checkKeyBindings(dir) {
  const issues = [];
  const seen = new Set();
  for (const text of readSources(dir)) {
    for (const match of text.matchAll(BIND)) {
      const combo = match[2];
      if (match[1] === "`" && combo.includes("${")) continue;
      if (seen.has(combo)) continue;
      seen.add(combo);
      const parsed = parseKeyCombo(combo);
      if (!parsed) issues.push({ code: "bad-key-combo", message: `ctx.keys.bind("${combo}") cannot be read as a shortcut` });
      else if (isReservedCombo(parsed)) issues.push({ code: "reserved-key", message: `ctx.keys.bind("${combo}") uses a key the island keeps (${RESERVED_KEYS.join(", ")})` });
    }
  }
  return issues;
}
