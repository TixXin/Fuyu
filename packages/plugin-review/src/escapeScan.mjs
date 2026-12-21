const BUILTIN_NAMES = [
  "Object", "Function", "Array", "Map", "WeakMap", "Set", "WeakSet", "Promise", "Reflect", "Proxy",
  "String", "Number", "Boolean", "Symbol", "RegExp", "Error", "Date", "ArrayBuffer", "SharedArrayBuffer",
  "DataView", "Uint8Array", "Int8Array", "Uint16Array", "Int16Array", "Uint32Array", "Int32Array",
  "Float32Array", "Float64Array", "BigInt64Array", "BigUint64Array",
].join("|");

const ASSIGN_TAIL = String.raw`(?:=(?![=>])|(?:[+\-*/%&|^]|\*\*|<<|>>>?|&&|\|\||\?\?)=)`;
const PROTO_TARGET = String.raw`\b(?:globalThis\s*\.\s*)?(?:${BUILTIN_NAMES})\s*\.\s*prototype\b`;

const PROTO_ASSIGN_RE = new RegExp(
  `${PROTO_TARGET}(?:\\s*\\.\\s*[A-Za-z_$][\\w$]*|\\s*\\[[^\\]\\n]+\\])*\\s*${ASSIGN_TAIL}`,
  "g",
);
const PROTO_DELETE_RE = new RegExp(
  String.raw`\bdelete\s+(?:globalThis\s*\.\s*)?(?:${BUILTIN_NAMES})\s*\.\s*prototype\b`,
  "g",
);
const PROTO_MUTATE_CALL_RE = new RegExp(
  String.raw`\b(?:Object\s*\.\s*(?:defineProperty|defineProperties|assign|setPrototypeOf)|Reflect\s*\.\s*(?:defineProperty|set|deleteProperty|setPrototypeOf))\s*\(\s*${PROTO_TARGET}`,
  "g",
);
const DUNDER_PROTO_ASSIGN_RE = new RegExp(
  String.raw`(?:\.\s*__proto__|\[\s*["'\x60]__proto__["'\x60]\s*\])(?:\s*\.\s*[A-Za-z_$][\w$]*|\s*\[[^\]\n]+\])*\s*${ASSIGN_TAIL}`,
  "g",
);

const MODULE_HOOK_CALL_RE = /\bregisterHooks\s*\(|\b(?:module|Module)\s*\.\s*register\s*\(|\b(?:module|Module)\s*\.\s*_(?:load|resolveFilename|extensions|cache|compile)\b|\bnew\s+Module\s*\(|\bModule\s*\.\s*prototype\s*\.\s*(?:_compile|load)\b/g;
const WORKER_THREAD_RE = /\bnew\s+(?:[\w$]+\s*\.\s*)?Worker\s*\(|\bpostMessageToThread\b/g;
const INSPECTOR_MAIN_THREAD_RE = /\bconnectToMainThread\b/g;
const GET_BUILTIN_MODULE_PREFIX_RE = /\bgetBuiltinModule\s*\(\s*$/;
const NON_LOCAL_MODULE_RE = /^(?:data|blob|https?):/i;
const HOST_INTERNAL_PACKAGE_RE = /^(?:@fuyu\/plugin-base\/(?:host|src)(?:\/|$)|fuyu-plugin\/(?:host|src)(?:\/|$)|cordis(?:\/|$)|@cordisjs\/)/;
const HOST_INTERNAL_PATH_RE = /(?:^|[\\/])(?:plugin-base[\\/]src[\\/]host|plugins-v3[\\/]host)(?:[\\/]|$)/;
const DYNAMIC_LOAD_PREFIX_RE = /(?:^|[^\w$.])(?:import|require)\s*\(\s*$/;

function redlineBuiltinOf(specifier) {
  if (typeof specifier !== "string" || !specifier) return null;
  const trimmed = specifier.trim();
  const bare = trimmed.startsWith("node:") ? trimmed.slice(5) : trimmed;
  const head = bare.split("/")[0];
  if (head === "inspector") return "inspector";
  if (head === "vm") return "vm";
  if (head === "worker_threads") return "worker-threads";
  return null;
}

export function isHostInternalSpecifier(specifier) {
  if (typeof specifier !== "string" || !specifier) return false;
  const trimmed = specifier.trim();
  return (
    NON_LOCAL_MODULE_RE.test(trimmed) ||
    HOST_INTERNAL_PACKAGE_RE.test(trimmed) ||
    HOST_INTERNAL_PATH_RE.test(trimmed)
  );
}

function collectCreateRequireBindings(masked) {
  const tracked = new Set(["createRequire"]);
  const skipRanges = [];
  for (const match of masked.matchAll(/\bimport\s*\{([^}]*)\}\s*from\b/g)) {
    const bodyStart = match.index + match[0].indexOf("{") + 1;
    const body = match[1];
    for (const part of body.matchAll(/\bcreateRequire\b(?:\s+as\s+([A-Za-z_$][\w$]*))?/g)) {
      skipRanges.push([bodyStart + part.index, bodyStart + part.index + part[0].length]);
      if (part[1]) tracked.add(part[1]);
    }
  }
  for (const match of masked.matchAll(/\b(?:const|let|var)\s*\{([^}]*)\}\s*=/g)) {
    const bodyStart = match.index + match[0].indexOf("{") + 1;
    const body = match[1];
    for (const part of body.matchAll(/\bcreateRequire\b(?:\s*:\s*([A-Za-z_$][\w$]*))?/g)) {
      skipRanges.push([bodyStart + part.index, bodyStart + part.index + part[0].length]);
      if (part[1]) tracked.add(part[1]);
    }
  }
  return { tracked, skipRanges };
}

function findClosingParen(text, openIndex) {
  let depth = 1;
  for (let i = openIndex + 1; i < text.length; i += 1) {
    const ch = text[i];
    if (ch === "(") depth += 1;
    else if (ch === ")") {
      depth -= 1;
      if (depth === 0) return i;
    }
  }
  return -1;
}

function scanCreateRequireSpoof(masked, stripped, push) {
  const { tracked, skipRanges } = collectCreateRequireBindings(masked);
  const inBinding = (idx) => skipRanges.some(([s, e]) => idx >= s && idx < e);
  for (const ident of tracked) {
    const escaped = ident.replace(/\$/g, "\\$");
    const re = new RegExp(`\\b${escaped}\\b`, "g");
    for (const match of masked.matchAll(re)) {
      const idx = match.index;
      if (inBinding(idx)) continue;
      let cursor = idx + match[0].length;
      while (cursor < masked.length && /\s/.test(masked[cursor])) cursor += 1;
      if (masked[cursor] !== "(") {
        if (masked[cursor] !== ":") push("create-require-spoof", idx);
        continue;
      }
      const closeIdx = findClosingParen(masked, cursor);
      if (closeIdx < 0) {
        push("create-require-spoof", idx);
        continue;
      }
      const arg = stripped.slice(cursor + 1, closeIdx).trim().replace(/,\s*$/, "").trim();
      if (arg !== "import.meta.url" && arg !== "__filename") {
        push("create-require-spoof", idx, arg.slice(0, 80));
      }
    }
  }
}

export function scanEscapeVectors({ masked, stripped, chainsList, push }) {
  const protoSeen = new Set();
  const markProto = (offset) => {
    if (protoSeen.has(offset)) return;
    protoSeen.add(offset);
    push("builtin-prototype-mutation", offset);
  };
  for (const re of [PROTO_ASSIGN_RE, PROTO_MUTATE_CALL_RE, PROTO_DELETE_RE]) {
    for (const match of masked.matchAll(re)) markProto(match.index);
  }
  for (const match of stripped.matchAll(DUNDER_PROTO_ASSIGN_RE)) markProto(match.index);
  for (const match of masked.matchAll(MODULE_HOOK_CALL_RE)) push("module-hook", match.index);
  for (const match of stripped.matchAll(INSPECTOR_MAIN_THREAD_RE)) push("inspector", match.index, "connectToMainThread");
  for (const match of masked.matchAll(WORKER_THREAD_RE)) push("worker-threads", match.index);
  scanCreateRequireSpoof(masked, stripped, push);
  for (const chain of chainsList) {
    const before = masked.slice(Math.max(0, chain.start - 40), chain.start);
    if (DYNAMIC_LOAD_PREFIX_RE.test(before)) {
      if (isHostInternalSpecifier(chain.value)) {
        push("host-internal-module", chain.start, chain.value.slice(0, 80));
      } else {
        const redMod = redlineBuiltinOf(chain.value);
        if (redMod && chain.parts.length > 1) push(redMod, chain.start, chain.value.slice(0, 80));
      }
    } else if (GET_BUILTIN_MODULE_PREFIX_RE.test(before)) {
      const redMod = redlineBuiltinOf(chain.value);
      if (redMod) push(redMod, chain.start, chain.value.slice(0, 80));
    }
  }
}
