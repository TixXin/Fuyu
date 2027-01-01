import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { schemas, tsType } from "./contracts.mjs";
import { slugOf } from "./markdown.mjs";
import { COMMON_TYPES, CONTENTS, FIELD_WORDS, NODE_GROUPS, NODES } from "./next-words.mjs";

const VIEW = fileURLToPath(new URL("../../../src/fuyu/sdk/view/src/", import.meta.url));
const code = (lang, text) => `\`\`\`${lang}\n${text}\n\`\`\``;
const folded = (title, text) => `<details>\n<summary>${title}</summary>\n\n${text}\n\n</details>`;
const camel = (text) => text.replace(/-(\w)/g, (_, letter) => letter.toUpperCase());
const pascal = (text) => camel(`-${text}`);

function blockAt(text, open) {
  let depth = 0;
  for (let i = open; i < text.length; i += 1) {
    if (text[i] === "{") depth += 1;
    if (text[i] === "}" && (depth -= 1) === 0) return text.slice(open + 1, i);
  }
  throw new Error("unclosed block");
}

function remark(docs) {
  const lines = docs.split("\n").map((line) => line.trim().replace(/^\/\/\/ ?/, ""));
  const first = lines.slice(0, lines.includes("") ? lines.indexOf("") : undefined).join("");
  const sentences = first.split(/(?<=。)/).filter((sentence) => !/见 \[/.test(sentence));
  return (sentences[0] ?? "").replace(/\[(`[^`]+`)\]/g, "$1").replace(/`/g, "").trim();
}

const DOCS = "((?:^[ \\t]*\\/\\/\\/.*\\n)*)((?:^[ \\t]*#\\[[^\\n]*\\]\\n)*)";

function readView() {
  const types = new Map();
  const makers = [];
  const entry = (name) => {
    if (!types.has(name)) types.set(name, { name, fields: [], variants: [], methods: [], starts: [] });
    return types.get(name);
  };
  for (const file of readdirSync(VIEW).filter((name) => name.endsWith(".rs") && name !== "check.rs").sort()) {
    const text = readFileSync(join(VIEW, file), "utf8").replaceAll("\r\n", "\n");
    for (const match of text.matchAll(new RegExp(`${DOCS}^pub (struct|enum) (\\w+) \\{`, "gm"))) {
      const type = Object.assign(entry(match[4]), { kind: match[3], about: remark(match[1]) });
      const body = blockAt(text, match.index + match[0].length - 1);
      if (type.kind === "struct") for (const [, docs, , name, rust] of body.matchAll(new RegExp(`${DOCS}^    pub (\\w+): (.+),$`, "gm"))) type.fields.push({ name, rust, docs: remark(docs) });
      else for (const [, docs, attributes, name, rest] of body.matchAll(new RegExp(`${DOCS}^    ([A-Z]\\w*)(.*)$`, "gm"))) if (!attributes.includes("serde(other)") && !attributes.includes("untagged")) type.variants.push({ name, rest: rest.replace(/,$/, "").replace(/#\[[^\]]*\] /g, ""), docs: remark(docs) });
    }
    for (const match of text.matchAll(/^impl (\w+) \{/gm)) {
      const type = entry(match[1]);
      for (const [, docs, , name, , args, back] of blockAt(text, match.index + match[0].length - 1).matchAll(new RegExp(`${DOCS}^    pub (?:const )?fn (\\w+)(<[^(]*>)?\\(([^\\n]*)\\)(?: -> ([^{]+?))? \\{`, "gm"))) {
        const own = /^(?:mut )?self\b/.test(args);
        const item = { name, args: args.replace(/^(?:mut )?self(?:, )?/, ""), docs: remark(docs) };
        if (own && back === "Self") type.methods.push(item);
        else if (!own && !args.startsWith("&") && /^(?:Self|\w+)$/.test(back ?? "") && (back === "Self" || back === match[1])) type.starts.push(item);
      }
    }
    for (const [, docs, , name, , args, back] of text.matchAll(new RegExp(`${DOCS}^pub fn (\\w+)(<[^(]*>)?\\(([^\\n]*)\\) -> (\\w+) \\{`, "gm"))) makers.push({ name, args, back, docs: remark(docs) });
    for (const [, name, list] of text.matchAll(/setters!\((\w+) \{([^}]*)\}\)/g)) entry(name).setters = [...list.matchAll(/(with_\w+) => \w+: ([^\n]+?)(?:,\s*$|,(?=\s*with_)|\s*$)/gm)].map((found) => ({ name: found[1], args: found[2].trim() }));
  }
  return { types, makers };
}

let read = null;
const view = () => (read ??= readView());

const shortArgs = (args) => args.replace(/: T\b/g, "").replace(/crate::/g, "")
  .replace(/impl Into<String>/g, "&str").replace(/impl Into<Node>/g, "Node")
  .replace(/impl IntoIterator<Item = (&?\w+)>/g, (_, item) => `[${item === "N" ? "Node" : item}]`);
const widthOf = (text) => [...text].reduce((sum, letter) => sum + (letter.charCodeAt(0) > 0x2e7f ? 2 : 1), 0);
const aligned = (rows) => {
  const fits = (row) => row.docs && row.text.length <= 42 && widthOf(row.docs) <= 46;
  const wide = Math.max(0, ...rows.filter(fits).map((row) => row.text.length));
  return rows.map((row) => {
    if (!row.docs) return row.text;
    return fits(row) ? `${row.text.padEnd(wide)}  // ${row.docs}` : `${row.text.match(/^ */)[0]}// ${row.docs}\n${row.text}`;
  }).join("\n");
};

const wordsFor = (name, docs, type = "") => docs || (name === "disabled" && /^(?:string|String)$/.test(type) ? "" : FIELD_WORDS[name.replace(/^with_/, "")]) || "";

function rustType(name) {
  const type = view().types.get(name);
  if (type.kind === "enum") return `enum ${name} {\n${aligned(type.variants.map((one) => ({ text: `    ${one.name}${one.rest},`, docs: one.docs })))}\n}`;
  const makers = view().makers.filter((one) => one.back === name).map((one) => ({ text: `${one.name}(${shortArgs(one.args)})`, docs: one.docs }));
  const starts = type.starts.filter((one) => !makers.length || one.name !== "new").map((one) => ({ text: `${name}::${one.name}(${shortArgs(one.args)})`, docs: one.docs }));
  const methods = type.methods.map((one) => ({ text: `    .${one.name}(${shortArgs(one.args)})`, docs: wordsFor(one.name, one.docs) }));
  const setters = (type.setters ?? []).filter((one) => !type.methods.some((method) => `with_${method.name}` === one.name)).map((one) => ({ text: `    .${one.name}(${one.args})`, docs: wordsFor(one.name, type.fields.find((field) => `with_${field.name}` === one.name)?.docs, one.args) }));
  const calls = [...makers, ...starts, ...methods, ...setters];
  return calls.length ? aligned(calls) : `${name} {\n${aligned(type.fields.map((field) => ({ text: `    ${field.name}: ${field.rust},`, docs: field.docs })))}\n}`;
}

function unionType(name, text) {
  if (text.length <= 84) return `type ${name} = ${text}`;
  const parts = [""];
  let depth = 0;
  for (const piece of text.split(/( \| )/)) {
    if (piece === " | " && depth === 0) {
      parts.push("");
      continue;
    }
    parts[parts.length - 1] += piece;
    depth += (piece.match(/[{[(<]/g) ?? []).length - (piece.match(/[}\])>]/g) ?? []).length;
  }
  return `type ${name} =\n${parts.map((part) => `  | ${part.replace(/^\{ kind: ('[\w-]+') \} & \{/, "{ kind: $1;")}`).join("\n")}`;
}

function nodeType(name, open = `type ${name} = {`, close = "}") {
  const schema = schemas[`view.${name}`];
  const docs = new Map(view().types.get(name)?.fields.map((field) => [field.name, field.docs]));
  if (schema?.[0] !== "object") return unionType(name, schema ? tsType(schema).replace(/ \| 'unknown'/, "") : "string");
  return `${open}\n${aligned(Object.entries(schema[1]).map(([key, value]) => ({ text: `  ${key}: ${tsType(value)}`, docs: wordsFor(key.replace("?", ""), docs.get(key.replace("?", "")), tsType(value)) })))}\n${close}`;
}

function usedTypes(name) {
  const { types } = view();
  const found = [];
  const visit = (one) => {
    const type = types.get(one);
    const text = [...type.fields.map((field) => field.rust), ...type.variants.map((variant) => variant.rest), ...type.methods.map((method) => method.args)].join(" ");
    for (const [next] of text.matchAll(/\b[A-Z]\w+\b/g)) {
      if (next === "Node" || next === name || COMMON_TYPES.includes(next) || !types.has(next) || !types.get(next).kind || found.includes(next) || isNode(next)) continue;
      found.push(next);
      visit(next);
    }
  };
  visit(name);
  return found;
}

const isNode = (name) => Object.keys(NODES).some((tag) => pascal(tag) === name);
const SHORTHAND = { stack: "view.column(children, props)\nview.row(children, props)", text: "view.text('文字', props)", button: "view.button('文字', act, props)" };

function typesOf(lang, name) {
  const used = usedTypes(name).filter((one) => lang === "rust" || Object.hasOwn(schemas, `view.${one}`));
  if (!used.length) return [];
  return [folded("用到的类型", used.map((one) => code(lang === "rust" ? "rust" : "ts", lang === "rust" ? rustType(one) : nodeType(one))).join("\n\n"))];
}

function guideLink(lang, page, title) {
  return page ? `例子见[${title}](/docs/next/${lang}/${page}/)。` : "";
}

const GUIDES = { view: "排版、文字和按钮", "view-input": "输入、表单和列表", "view-media": "图片、图表和画布", places: "把内容放在哪" };

export function nodesReference(lang) {
  const listed = Object.entries(schemas["view.Node"][1]).map(([tag]) => tag).filter((tag) => tag !== "unknown");
  const unnamed = listed.filter((tag) => !NODES[tag]);
  const gone = Object.keys(NODES).filter((tag) => !listed.includes(tag));
  if (unnamed.length || gone.length) throw new Error(`view nodes without words: ${unnamed.join(", ")}; words without a node: ${gone.join(", ")}`);
  const call = (tag) => (lang === "rust" ? view().makers.filter((one) => one.back === pascal(tag)).map((one) => one.name).join("`、`") || `${pascal(tag)}::new` : tag === "stack" ? "view.column`、`view.row" : `view.${camel(tag)}`);
  const heading = (title, name) => `${title} \`${name}\``;
  const nodeHeading = (tag) => heading(NODES[tag].title, lang === "rust" ? pascal(tag) : camel(tag));
  const row = (tag) => `| [${NODES[tag].title}](#${slugOf(nodeHeading(tag).replace(/`/g, ""))}) | \`${call(tag)}\` | ${NODES[tag].about} |`;
  const groups = NODE_GROUPS.map(({ key, title, page }) => {
    const tags = Object.keys(NODES).filter((tag) => NODES[tag].group === key);
    const parts = tags.map((tag) => {
      const name = pascal(tag);
      const open = `view.${camel(tag)}({`;
      const written = lang === "rust" ? code("rust", rustType(name)) : code("ts", `${SHORTHAND[tag] ? `${SHORTHAND[tag]}\n\n` : ""}${nodeType(name, open, "})")}`);
      return [`### ${nodeHeading(tag)}`, `${NODES[tag].about}。`, written, ...typesOf(lang, name)].join("\n\n");
    });
    return [`## ${title}`, `| 组件 | 写法 | 做什么 |\n|---|---|---|\n${tags.map(row).join("\n")}`, guideLink(lang, page, GUIDES[page]), ...parts].filter(Boolean).join("\n\n");
  });
  const contents = Object.entries(CONTENTS).map(([name, { title, rust, node, about }]) => [`### ${heading(title, name)}`, `${about}。用 \`${lang === "rust" ? rust : node}\` 放上去。`, code(lang === "rust" ? "rust" : "ts", lang === "rust" ? rustType(name) : nodeType(name)), ...typesOf(lang, name)].join("\n\n"));
  const common = COMMON_TYPES.filter((name) => name !== "Action").map((name) => code(lang === "rust" ? "rust" : "ts", lang === "rust" ? rustType(name) : nodeType(name)));
  const intro = lang === "rust"
    ? "每个组件先用小写的函数建出来，再用点号接着写要改的地方，没写的用默认值。下面每块代码的第一行是怎么建，后面缩进的是能接什么。写 `&str` 的地方 `String` 也行，写 `[…]` 的地方数组和 `Vec` 都行，没写类型的是你的动作。都从 `fuyu_plugin::view` 引入。"
    : "每个组件是 `view` 上的一个方法，参数是一个对象。带问号的可以不写。`on` 这类收动作的字段用 `view.action(动作)` 填，`view.button` 直接写动作就行。类型都从 `@fuyu-app/plugin` 导出。";
  return [
    intro,
    "一棵组件树最多 500 个组件、12 层，写成 JSON 最多 256 KB。",
    ...groups,
    "## 放上去的内容",
    `这几样不是组件，由插件主动放到岛上，浮屿来排版。${guideLink(lang, "places", GUIDES.places)}`,
    ...contents,
    "## 公用的类型",
    "上面反复出现的档位、颜色和图标。",
    ...common,
  ].join("\n\n");
}
