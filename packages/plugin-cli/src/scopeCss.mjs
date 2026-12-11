const GROUPING_AT_RULES = new Set(["media", "supports", "container", "layer", "document", "-moz-document", "starting-style"]);
const DOCUMENT_COMPOUND = /^(?::root|html|body)$/i;
const HOST_ANCESTOR = /(?:^|[^\w-])\.(?:island|settings-stage|side-dock|plugin-window-stage|plugin-try)(?:[\w-]*)|\[data-theme\b/;
const SLOT_COMPOUND = /^\.plugin-slot(?![\w-])/;
const COMBINATORS = new Set([">", "+", "~"]);

export function scopeSelectorOf(plugin) {
  return `:where(.plugin-slot)[data-plugin=${JSON.stringify(plugin)}]`;
}

function skipString(text, at) {
  const quote = text[at];
  let index = at + 1;
  while (index < text.length && text[index] !== quote) index += text[index] === "\\" ? 2 : 1;
  return Math.min(index + 1, text.length);
}

function stripComments(css) {
  let out = "";
  let index = 0;
  while (index < css.length) {
    const char = css[index];
    if (char === '"' || char === "'") {
      const end = skipString(css, index);
      out += css.slice(index, end);
      index = end;
    } else if (char === "/" && css[index + 1] === "*") {
      const end = css.indexOf("*/", index + 2);
      index = end < 0 ? css.length : end + 2;
    } else {
      out += char;
      index += 1;
    }
  }
  return out;
}

function readUntil(text, at, stops) {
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

function matchingBrace(text, open) {
  let depth = 0;
  let index = open;
  while (index < text.length) {
    const char = text[index];
    if (char === '"' || char === "'") {
      index = skipString(text, index);
      continue;
    }
    if (char === "{") depth += 1;
    else if (char === "}") {
      depth -= 1;
      if (depth === 0) return index;
    }
    index += 1;
  }
  return text.length;
}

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

function compounds(selector) {
  const out = [];
  let current = "";
  let index = 0;
  let depth = 0;
  const flush = () => {
    if (current) out.push(current);
    current = "";
  };
  while (index < selector.length) {
    const char = selector[index];
    if (char === '"' || char === "'") {
      const end = skipString(selector, index);
      current += selector.slice(index, end);
      index = end;
      continue;
    }
    if (char === "(" || char === "[") depth += 1;
    else if ((char === ")" || char === "]") && depth > 0) depth -= 1;
    if (depth === 0 && /\s/.test(char)) {
      flush();
      index += 1;
      continue;
    }
    if (depth === 0 && COMBINATORS.has(char)) {
      flush();
      out.push(char);
      index += 1;
      continue;
    }
    current += char;
    index += 1;
  }
  flush();
  return out;
}

function scopeSelector(raw, scope, found) {
  const selector = raw.trim();
  if (!selector) return selector;
  const parts = compounds(selector);
  let documentHit = null;
  while (parts.length > 0 && DOCUMENT_COMPOUND.test(parts[0])) {
    documentHit ??= selector;
    parts.shift();
    if (COMBINATORS.has(parts[0])) parts.shift();
  }
  if (documentHit) found.push({ kind: "document", selector: documentHit });
  if (parts.length === 0) return scope;
  if (parts[0] === "&" || SLOT_COMPOUND.test(parts[0])) {
    parts[0] = parts[0] === "&" ? scope : `${scope}${parts[0]}`;
    return parts.join(" ");
  }
  if (HOST_ANCESTOR.test(parts[0])) {
    const [ancestor, ...rest] = parts;
    if (COMBINATORS.has(rest[0])) rest.shift();
    found.push({ kind: "host", selector });
    return rest.length ? `${ancestor} ${scope} ${rest.join(" ")}` : `${ancestor} ${scope}`;
  }
  return `${scope} ${parts.join(" ")}`;
}

function scopeBlock(css, scope, found) {
  let out = "";
  let index = 0;
  while (index < css.length) {
    const stop = readUntil(css, index, "{};");
    const prelude = css.slice(index, stop);
    if (stop >= css.length) {
      out += prelude;
      break;
    }
    const char = css[stop];
    if (char === ";" || char === "}") {
      out += prelude + char;
      index = stop + 1;
      continue;
    }
    const close = matchingBrace(css, stop);
    const body = css.slice(stop + 1, close);
    const head = prelude.trim();
    const lead = prelude.slice(0, prelude.length - prelude.trimStart().length);
    if (head.startsWith("@")) {
      const name = /^@([\w-]+)/.exec(head)?.[1]?.toLowerCase() ?? "";
      out += `${lead}${head} {${GROUPING_AT_RULES.has(name) ? scopeBlock(body, scope, found) : body}}`;
    } else {
      const selectors = splitTopLevel(head, ",").map((selector) => scopeSelector(selector, scope, found));
      out += `${lead}${selectors.join(", ")} {${body}}`;
    }
    index = close + 1;
  }
  return out;
}

export function scopeCss(css, plugin) {
  const found = [];
  const scoped = scopeBlock(stripComments(css), scopeSelectorOf(plugin), found);
  return { css: scoped, found };
}
