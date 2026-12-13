import {
  collectSymbols,
  formatName,
  isKeyframesRule,
  matchingBrace,
  matchingParen,
  readUntil,
  rewriteDeclarations,
  rewriteKeyframesBody,
  skipString,
  splitTopLevel,
  unquote,
} from "./scopeCssSymbols.mjs";

export { splitTopLevel };

const GROUPING_AT_RULES = new Set(["media", "supports", "container", "layer", "document", "-moz-document", "starting-style"]);
const DOCUMENT_EXACT = /^(?::root|html|body)$/i;
const DOCUMENT_COMPOUND = /^(?::root|html|body)(?=[.#[:])/i;
const HOST_ANCESTOR = /(?:^|[^\w-])(?:\.(?:island-light|island-dark|island(?:__[\w-]+|--[\w-]+)?|settings-stage(?:--[\w-]+)?|side-dock(?:-root|-stage|-drawer|-strip)?|plugin-window-stage(?:--[\w-]+)?|plugin-try(?:--[\w-]+)?|desktop-widgets-root)(?![\w-])|\[data-theme(?:\b|=|\]))/;
const SLOT_COMPOUND = /^\.plugin-slot(?![\w-])/;
const SCOPE_PSEUDO = /^:scope(?![\w-])/;
const COMBINATORS = new Set([">", "+", "~"]);

export function scopeHashOf(plugin) {
  let hash = 0x811c9dc5;
  for (const byte of new TextEncoder().encode(String(plugin))) hash = Math.imul(hash ^ byte, 0x01000193);
  return (hash >>> 0).toString(16).padStart(8, "0");
}

export function scopeSelectorOf(plugin) {
  return `:where(.plugin-slot)[data-plugin=${JSON.stringify(plugin)}]`;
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

function scopeSelector(raw, scope, found, inScope = false) {
  const selector = raw.trim();
  if (!selector) return selector;
  const parts = compounds(selector);
  let documentHit = null;
  const docAncestors = [];
  while (parts.length > 0 && (DOCUMENT_EXACT.test(parts[0]) || DOCUMENT_COMPOUND.test(parts[0]))) {
    documentHit ??= selector;
    const first = parts.shift();
    if (DOCUMENT_COMPOUND.test(first)) {
      docAncestors.push(first);
      if (COMBINATORS.has(parts[0])) {
        const next = parts[1];
        if (next && (DOCUMENT_EXACT.test(next) || DOCUMENT_COMPOUND.test(next))) docAncestors.push(parts.shift());
        else parts.shift();
      }
    } else {
      if (docAncestors.length > 0) docAncestors.push(first);
      if (COMBINATORS.has(parts[0])) parts.shift();
    }
  }
  if (documentHit) found.push({ kind: "document", selector: documentHit });
  if (docAncestors.length > 0) {
    const prefix = docAncestors.join(" ");
    if (parts.length === 0) return `${prefix} ${scope}`;
    if (parts[0] === "&" || SLOT_COMPOUND.test(parts[0])) {
      parts[0] = parts[0] === "&" ? scope : `${scope}${parts[0]}`;
      return `${prefix} ${parts.join(" ")}`;
    }
    if (HOST_ANCESTOR.test(parts[0])) {
      const [ancestor, ...rest] = parts;
      if (COMBINATORS.has(rest[0])) rest.shift();
      found.push({ kind: "host", selector });
      return rest.length ? `${prefix} ${ancestor} ${scope} ${rest.join(" ")}` : `${prefix} ${ancestor} ${scope}`;
    }
    return `${prefix} ${scope} ${parts.join(" ")}`;
  }
  if (parts.length === 0) return scope;
  if (inScope && SCOPE_PSEUDO.test(parts[0])) return parts.join(" ");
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

function rewriteScopePrelude(head, scope, found) {
  const rest = head.slice("@scope".length).trim();
  if (!rest) return `@scope (${scope})`;
  if (rest.startsWith("(")) {
    const close = matchingParen(rest, 0);
    const inner = rest.slice(1, close);
    const tail = rest.slice(close + 1);
    const scopedInner = splitTopLevel(inner, ",").map((sel) => scopeSelector(sel, scope, found, false)).join(", ");
    return `@scope (${scopedInner})${tail}`;
  }
  return `@scope (${scope}) ${rest}`;
}

function scopeBlock(css, scope, found, symbols, inScope = false) {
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
      out += (char === ";" && !prelude.trimStart().startsWith("@") ? rewriteDeclarations(prelude, symbols) : prelude) + char;
      index = stop + 1;
      continue;
    }
    const close = matchingBrace(css, stop);
    const body = css.slice(stop + 1, close);
    const head = prelude.trim();
    const lead = prelude.slice(0, prelude.length - prelude.trimStart().length);
    if (head.startsWith("@")) {
      const name = /^@([\w-]+)/.exec(head)?.[1]?.toLowerCase() ?? "";
      if (GROUPING_AT_RULES.has(name)) {
        out += `${lead}${head} {${scopeBlock(body, scope, found, symbols, inScope)}}`;
      } else if (name === "scope") {
        out += `${lead}${rewriteScopePrelude(head, scope, found)} {${scopeBlock(body, scope, found, symbols, true)}}`;
      } else if (isKeyframesRule(name)) {
        const atPrefix = /^@[\w-]+\s+/.exec(head)?.[0] ?? `@${name} `;
        const { quote, value } = unquote(head.slice(atPrefix.length));
        const mapped = symbols.keyframes.get(value);
        out += `${lead}${mapped ? `${atPrefix}${formatName(mapped, quote)}` : head} {${rewriteKeyframesBody(body, symbols)}}`;
      } else if (name === "property") {
        const match = /^(@property\s+)(--[\w-]+)$/i.exec(head);
        const mapped = match ? symbols.properties.get(match[2]) : undefined;
        out += `${lead}${mapped ? `${match[1]}${mapped}` : head} {${body}}`;
      } else if (name === "counter-style") {
        const match = /^(@counter-style\s+)([\w-]+)$/i.exec(head);
        const mapped = match ? symbols.counterStyles.get(match[2]) : undefined;
        out += `${lead}${mapped ? `${match[1]}${mapped}` : head} {${rewriteDeclarations(body, symbols)}}`;
      } else if (name === "font-face") {
        out += `${lead}${head} {${rewriteDeclarations(body, symbols)}}`;
      } else {
        out += `${lead}${head} {${body}}`;
      }
    } else {
      const selectors = splitTopLevel(head, ",").map((selector) => scopeSelector(selector, scope, found, inScope));
      out += `${lead}${selectors.join(", ")} {${rewriteDeclarations(body, symbols)}}`;
    }
    index = close + 1;
  }
  return out;
}

export function scopeCss(css, plugin) {
  const clean = stripComments(css);
  const hash = scopeHashOf(plugin);
  const symbols = {
    keyframes: new Map(),
    properties: new Map(),
    counterStyles: new Map(),
    fontFaces: new Map(),
  };
  collectSymbols(clean, hash, GROUPING_AT_RULES, symbols);
  const found = [];
  const scoped = scopeBlock(clean, scopeSelectorOf(plugin), found, symbols, false);
  return { css: scoped, found };
}
