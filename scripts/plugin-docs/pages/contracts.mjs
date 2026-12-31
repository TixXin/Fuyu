import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { contracts, schemas } from "../../../src/fuyu/sdk/node/scripts/read-rust.mjs";

const SDK = fileURLToPath(new URL("../../../src/fuyu/sdk/", import.meta.url));

function blockAt(text, open) {
  let depth = 0;
  for (let i = open; i < text.length; i += 1) {
    if (text[i] === "{") depth += 1;
    if (text[i] === "}" && (depth -= 1) === 0) return text.slice(open + 1, i);
  }
  throw new Error("unclosed block");
}

const dedent = (text) => {
  const lines = text.replace(/^\n+|\s+$/g, "").split("\n");
  const indent = Math.min(...lines.filter((line) => line.trim()).map((line) => line.match(/^ */)[0].length));
  return lines.map((line) => line.slice(indent)).join("\n");
};

function crateSources() {
  return ["contracts", "system"].flatMap((parent) => readdirSync(join(SDK, parent), { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .flatMap((entry) => {
      const root = join(SDK, parent, entry.name);
      const crate = readFileSync(join(root, "Cargo.toml"), "utf8").match(/^name = "([^"]+)"/m)[1];
      return readdirSync(join(root, "src"), { recursive: true })
        .map((path) => path.replaceAll("\\", "/"))
        .filter((path) => path.endsWith(".rs") && !/(^|\/)(fake|tests)([./])/.test(path))
        .sort()
        .map((path) => ({ crate, module: path.replace(/\.rs$/, "").replace(/(^|\/)(lib|mod)$/, "").replaceAll("/", "::"), text: readFileSync(join(root, "src", path), "utf8").replaceAll("\r\n", "\n") }));
    }));
}

function rustTypes(source) {
  const types = new Map();
  for (const match of source.text.matchAll(/((?:^\/\/\/.*\n)*)((?:^#\[[^\n]*\]\n)*)^pub (struct|enum) (\w+)\s*([{(;])/gm)) {
    const [whole, docs, , kind, name, open] = match;
    if (types.has(name)) continue;
    const at = match.index + whole.length - 1;
    const body = open === "{" ? `pub ${kind} ${name} {${blockAt(source.text, at).replace(/^\s*#\[[^\n]*\]\n/gm, "")}}` : `pub ${kind} ${name}${source.text.slice(at, source.text.indexOf(";", at) + 1)}`;
    types.set(name, `${docs}${body}`);
  }
  return types;
}

function memberDocs(body) {
  const docs = new Map();
  for (const match of body.matchAll(/((?:^[ \t]*\/\/\/.*\n)+)[ \t]*(?:async fn|stream fn|state|event) (\w+)/gm)) {
    docs.set(match[2], match[1].split("\n").map((line) => line.trim().replace(/^\/\/\/ ?/, "")).filter(Boolean).join(" "));
  }
  return docs;
}

export function readContracts() {
  const sources = crateSources();
  const found = new Map();
  for (const source of sources) {
    for (const match of source.text.matchAll(/(?:^[ \t]*\/\/\/.*\n)*[ \t]*pub trait (\w+) as (\w+)\s*=\s*"([^"]+)"\s*\{/gm)) {
      const [whole, trait, symbol, id] = match;
      const body = blockAt(source.text, match.index + whole.length - 1);
      const types = rustTypes(source);
      const wanted = [];
      const visit = (text) => {
        for (const [name] of text.replace(/^\s*\/\/.*$/gm, "").matchAll(/\b[A-Z]\w+\b/g)) {
          if (!types.has(name) || wanted.includes(name)) continue;
          wanted.push(name);
          visit(types.get(name).replace(/^pub (?:struct|enum) \w+/m, ""));
        }
      };
      visit(body);
      found.set(id, { id, trait, symbol, crate: source.crate, path: [source.crate.replaceAll("-", "_"), source.module].filter(Boolean).join("::"), body: dedent(body), docs: memberDocs(body), types: wanted.map((name) => types.get(name)) });
    }
  }
  for (const [symbol, contract] of Object.entries(contracts)) {
    const entry = found.get(contract.name);
    if (!entry) throw new Error(`no Rust source for ${contract.name}`);
    entry.node = { symbol, contract };
  }
  return found;
}

const BASIC = { String: "string", bool: "boolean", "()": "null", bytes: "Uint8Array", json: "Json", RawValue: "unknown", sql: "null | bigint | number | string | Uint8Array", i64: "bigint", u64: "bigint" };
const typeName = (id) => id.split(".").at(-1);

export function tsType(type) {
  if (typeof type === "string") return BASIC[type] ?? (/^[iuf]\d+$/.test(type) ? "number" : typeName(type));
  const [kind, inner, tag] = type;
  const entries = () => Object.entries(inner);
  if (kind === "option") return `${tsType(inner)} | null`;
  if (kind === "array" || kind === "known") return /^\w+$/.test(tsType(inner)) ? `${tsType(inner)}[]` : `Array<${tsType(inner)}>`;
  if (kind === "tuple") return `[${type.slice(1).map(tsType).join(", ")}]`;
  if (kind === "map") return `Record<string, ${tsType(inner)}>`;
  if (kind === "union") return inner.map(tsType).join(" | ");
  if (kind === "object") return entries().length ? `{ ${entries().map(([key, value]) => (key === "*" ? "[key: string]: unknown" : `${key}: ${tsType(value)}`)).join("; ")} }` : "{}";
  if (kind === "enum") return entries().map(([key, value]) => (tag ? `{ ${tag}: '${key}' }${value ? ` & ${tsType(value)}` : ""}` : value ? `{ ${/^\w+$/.test(key) ? key : `'${key}'`}: ${tsType(value)} }` : `'${key}'`)).join(" | ");
  throw new Error(`unknown type ${kind}`);
}

export function tsDeclarations(types) {
  const names = [];
  const visit = (type) => {
    if (typeof type === "string") {
      if (!Object.hasOwn(schemas, type) || type.startsWith("view.") || names.includes(type)) return;
      names.push(type);
      visit(schemas[type]);
    } else if (type && typeof type === "object") Object.values(type).forEach(visit);
  };
  types.forEach(visit);
  return names.map((name) => {
    const schema = schemas[name];
    if (schema[0] !== "object" || !Object.keys(schema[1]).length) return `type ${typeName(name)} = ${tsType(schema)}`;
    return `type ${typeName(name)} = {\n${Object.entries(schema[1]).map(([key, value]) => `  ${key === "*" ? "[key: string]: unknown" : `${key}: ${tsType(value)}`}`).join("\n")}\n}`;
  });
}

export { schemas };
