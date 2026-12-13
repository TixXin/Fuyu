const KEYFRAMES_AT_RULES = new Set(["keyframes", "-webkit-keyframes", "-moz-keyframes", "-o-keyframes"]);
const ANIMATION_KEYWORDS = new Set([
  "none", "normal", "reverse", "alternate", "alternate-reverse", "forwards", "backwards", "both",
  "running", "paused", "infinite", "ease", "ease-in", "ease-out", "ease-in-out", "linear",
  "step-start", "step-end", "auto", "initial", "inherit", "unset", "revert", "revert-layer",
]);
const COUNTER_KEYWORDS = new Set([
  "none", "disc", "circle", "square", "decimal", "decimal-leading-zero", "lower-roman", "upper-roman",
  "lower-greek", "lower-latin", "upper-latin", "armenian", "georgian", "lower-alpha", "upper-alpha",
  "inside", "outside", "initial", "inherit", "unset", "revert", "revert-layer",
]);

export function skipString(text, at) {
  const quote = text[at];
  let index = at + 1;
  while (index < text.length && text[index] !== quote) index += text[index] === "\\" ? 2 : 1;
  return Math.min(index + 1, text.length);
}

export function readUntil(text, at, stops) {
  let index = at;
  let depth = 0;
  while (index < text.length) {
    const char = text[index];
    if (char === '"' || char === "'") {
      index = skipString(text, index);
      continue;
    }
    if (char === "(" || char === "[") depth += 1;
    else if ((char === ")" || char === "]") && depth > 0) depth -= 1;
    else if (depth === 0 && stops.includes(char)) return index;
    index += 1;
  }
  return index;
}

export function matchingPair(text, open, openChar, closeChar) {
  let depth = 0;
  let index = open;
  while (index < text.length) {
    const char = text[index];
    if (char === '"' || char === "'") {
      index = skipString(text, index);
      continue;
    }
    if (char === openChar) depth += 1;
    else if (char === closeChar) {
      depth -= 1;
      if (depth === 0) return index;
    }
    index += 1;
  }
  return text.length;
}

export const matchingBrace = (text, open) => matchingPair(text, open, "{", "}");
export const matchingParen = (text, open) => matchingPair(text, open, "(", ")");

export function splitTopLevel(text, separator) {
  const parts = [];
  let start = 0;
  let index = 0;
  let depth = 0;
  while (index < text.length) {
    const char = text[index];
    if (char === '"' || char === "'") {
      index = skipString(text, index);
      continue;
    }
    if (char === "(" || char === "[") depth += 1;
    else if ((char === ")" || char === "]") && depth > 0) depth -= 1;
    else if (depth === 0 && char === separator) {
      parts.push(text.slice(start, index));
      start = index + 1;
    }
    index += 1;
  }
  parts.push(text.slice(start));
  return parts;
}

export function isKeyframesRule(name) {
  return KEYFRAMES_AT_RULES.has(name);
}

export function unquote(token) {
  const trimmed = token.trim();
  if (trimmed.length >= 2 && ((trimmed.startsWith('"') && trimmed.endsWith('"')) || (trimmed.startsWith("'") && trimmed.endsWith("'")))) {
    return { quote: trimmed[0], value: trimmed.slice(1, -1) };
  }
  return { quote: "", value: trimmed };
}

export function formatName(value, quote) {
  if (quote) return `${quote}${value}${quote}`;
  return /[\s,"']/.test(value) ? JSON.stringify(value) : value;
}

export function collectSymbols(css, hash, groupingRules, symbols) {
  let index = 0;
  while (index < css.length) {
    const stop = readUntil(css, index, "{};");
    if (stop >= css.length) break;
    const char = css[stop];
    if (char === ";" || char === "}") {
      index = stop + 1;
      continue;
    }
    const close = matchingBrace(css, stop);
    const body = css.slice(stop + 1, close);
    const head = css.slice(index, stop).trim();
    if (head.startsWith("@")) {
      const name = /^@([\w-]+)/.exec(head)?.[1]?.toLowerCase() ?? "";
      if (groupingRules.has(name) || name === "scope") {
        collectSymbols(body, hash, groupingRules, symbols);
      } else if (KEYFRAMES_AT_RULES.has(name)) {
        const { value } = unquote(head.replace(/^@[\w-]+\s+/, ""));
        if (value && !ANIMATION_KEYWORDS.has(value.toLowerCase())) {
          symbols.keyframes.set(value, `${value}--fuyu-${hash}`);
        }
      } else if (name === "property") {
        const match = /^@property\s+(--[\w-]+)$/i.exec(head);
        if (match && !match[1].startsWith("--fuyu-plugin-")) {
          symbols.properties.set(match[1], `${match[1]}--fuyu-${hash}`);
        }
      } else if (name === "counter-style") {
        const match = /^@counter-style\s+([\w-]+)$/i.exec(head);
        if (match && !COUNTER_KEYWORDS.has(match[1].toLowerCase())) {
          symbols.counterStyles.set(match[1], `${match[1]}--fuyu-${hash}`);
        }
      } else if (name === "font-face") {
        for (const decl of splitTopLevel(body, ";")) {
          const colon = readUntil(decl, 0, ":");
          if (colon >= decl.length || decl.slice(0, colon).trim().toLowerCase() !== "font-family") continue;
          const { value } = unquote(decl.slice(colon + 1));
          if (value) symbols.fontFaces.set(value.toLowerCase(), `${value}--fuyu-${hash}`);
        }
      }
    }
    index = close + 1;
  }
}

function splitImportant(raw) {
  const match = /(\s*!important\s*)$/i.exec(raw);
  return match ? [raw.slice(0, match.index), match[1]] : [raw, ""];
}

function rewriteTokens(text, map, skip) {
  let out = "";
  let index = 0;
  while (index < text.length) {
    const char = text[index];
    if (char === '"' || char === "'") {
      const end = skipString(text, index);
      const token = text.slice(index, end);
      const { quote, value } = unquote(token);
      const mapped = !skip.has(value.toLowerCase()) ? map.get(value) : undefined;
      out += mapped ? formatName(mapped, quote) : token;
      index = end;
      continue;
    }
    if (char === "(") {
      const end = matchingParen(text, index);
      out += text.slice(index, Math.min(end + 1, text.length));
      index = Math.min(end + 1, text.length);
      continue;
    }
    if (/[\w-]/.test(char)) {
      let end = index + 1;
      while (end < text.length && /[\w-]/.test(text[end])) end += 1;
      const word = text.slice(index, end);
      if (text[end] === "(") {
        const parenEnd = matchingParen(text, end);
        out += text.slice(index, Math.min(parenEnd + 1, text.length));
        index = Math.min(parenEnd + 1, text.length);
        continue;
      }
      const mapped = !skip.has(word.toLowerCase()) ? map.get(word) : undefined;
      out += mapped ?? word;
      index = end;
      continue;
    }
    out += char;
    index += 1;
  }
  return out;
}

function rewriteVarReferences(value, properties, allowBare) {
  let out = "";
  let index = 0;
  while (index < value.length) {
    const char = value[index];
    if (char === '"' || char === "'") {
      const end = skipString(value, index);
      out += value.slice(index, end);
      index = end;
      continue;
    }
    if (value.startsWith("--", index) && (index === 0 || !/[\w-]/.test(value[index - 1]))) {
      let end = index + 2;
      while (end < value.length && /[\w-]/.test(value[end])) end += 1;
      const prop = value.slice(index, end);
      const inVar = /\bvar\(\s*$/i.test(value.slice(0, index));
      out += (inVar || allowBare) && properties.has(prop) ? properties.get(prop) : prop;
      index = end;
      continue;
    }
    out += char;
    index += 1;
  }
  return out;
}

function rewriteFontFamilyList(value, fontFaces) {
  return splitTopLevel(value, ",")
    .map((entry) => {
      const lead = entry.slice(0, entry.length - entry.trimStart().length);
      const trail = entry.slice(entry.trimEnd().length);
      const { quote, value: raw } = unquote(entry);
      const mapped = fontFaces.get(raw.toLowerCase());
      return mapped ? `${lead}${formatName(mapped, quote)}${trail}` : entry;
    })
    .join(",");
}

function rewriteDeclarationValue(propLower, rawValue, symbols) {
  const [core, important] = splitImportant(rawValue);
  let value = core;
  if (symbols.properties.size > 0) {
    value = rewriteVarReferences(value, symbols.properties, propLower === "transition" || propLower === "transition-property");
  }
  if (symbols.keyframes.size > 0 && (propLower === "animation" || propLower === "animation-name" || propLower === "-webkit-animation" || propLower === "-webkit-animation-name")) {
    value = splitTopLevel(value, ",").map((item) => rewriteTokens(item, symbols.keyframes, ANIMATION_KEYWORDS)).join(",");
  }
  if (symbols.counterStyles.size > 0 && (propLower === "list-style" || propLower === "list-style-type" || propLower === "fallback")) {
    value = rewriteTokens(value, symbols.counterStyles, COUNTER_KEYWORDS);
  }
  if (symbols.fontFaces.size > 0 && propLower === "font-family") {
    value = rewriteFontFamilyList(value, symbols.fontFaces);
  } else if (symbols.fontFaces.size > 0 && propLower === "font") {
    const parts = splitTopLevel(value, ",");
    if (parts.length > 0) {
      let first = parts[0];
      for (const [lower, mapped] of symbols.fontFaces) {
        const escaped = lower.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
        first = first.replace(new RegExp(`(["'])${escaped}\\1`, "gi"), (_, q) => formatName(mapped, q));
        first = first.replace(new RegExp(`(^|\\s)(${escaped})(?=$|\\s)`, "gi"), (_, space) => `${space}${formatName(mapped, "")}`);
      }
      parts[0] = first;
      for (let i = 1; i < parts.length; i += 1) parts[i] = rewriteFontFamilyList(parts[i], symbols.fontFaces);
      value = parts.join(",");
    }
  }
  return value + important;
}

export function rewriteDeclarations(body, symbols) {
  if (symbols.keyframes.size === 0 && symbols.properties.size === 0 && symbols.counterStyles.size === 0 && symbols.fontFaces.size === 0) {
    return body;
  }
  return splitTopLevel(body, ";")
    .map((segment) => {
      if (!segment.trim()) return segment;
      const colon = readUntil(segment, 0, ":");
      if (colon >= segment.length) return segment;
      const rawProp = segment.slice(0, colon);
      const rawVal = segment.slice(colon + 1);
      const propTrim = rawProp.trim();
      const mappedProp = symbols.properties.has(propTrim) ? rawProp.replace(propTrim, symbols.properties.get(propTrim)) : rawProp;
      return `${mappedProp}:${rewriteDeclarationValue(propTrim.toLowerCase(), rawVal, symbols)}`;
    })
    .join(";");
}

export function rewriteKeyframesBody(body, symbols) {
  if (symbols.properties.size === 0) return body;
  let out = "";
  let index = 0;
  while (index < body.length) {
    const stop = readUntil(body, index, "{};");
    const prelude = body.slice(index, stop);
    if (stop >= body.length) {
      out += prelude;
      break;
    }
    const char = body[stop];
    if (char === ";" || char === "}") {
      out += prelude + char;
      index = stop + 1;
      continue;
    }
    const close = matchingBrace(body, stop);
    out += `${prelude}{${rewriteDeclarations(body.slice(stop + 1, close), symbols)}}`;
    index = close + 1;
  }
  return out;
}
