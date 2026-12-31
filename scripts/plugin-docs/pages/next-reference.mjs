import { readContracts, schemas, tsDeclarations, tsType } from "./contracts.mjs";
import { NODES, SERVICES } from "./next-words.mjs";

const code = (lang, text) => `\`\`\`${lang}\n${text}\n\`\`\``;
const folded = (title, text) => `<details>\n<summary>${title}</summary>\n\n${text}\n\n</details>`;

function rustSection(service) {
  const parts = [code("rust", `use ${service.path}::${service.symbol};\n\nlet service = cx.service::<${service.symbol}>();`), code("rust", service.body)];
  if (service.types.length) parts.push(folded("请求和返回的类型", code("rust", service.types.join("\n\n"))));
  return { meta: `依赖 \`${service.crate}\``, parts };
}

function nodeSection(service) {
  const { symbol, contract } = service.node;
  const comment = (name) => (service.docs.get(name) ? `// ${service.docs.get(name)}\n` : "");
  const methods = Object.entries(contract.methods).map(([name, spec]) => {
    const input = spec.input === "()" ? "" : `request: ${tsType(spec.input)}`;
    if (spec.stream) return `${comment(name)}${name}(${input || "request: null"}, { onPart: (part: ${tsType(spec.output)}) => void, signal? }): Promise<null>`;
    return `${comment(name)}${name}(${input}): Promise<${tsType(spec.output)}>`;
  });
  const signals = ["states", "events"].flatMap((kind) => Object.entries(contract[kind]).map(([name, spec]) => `${comment(name)}${symbol}.${kind}.${name}: ${spec.input === "()" ? "" : `(${tsType(spec.input)}) => `}${tsType(spec.output)}`));
  const types = tsDeclarations([contract]);
  const parts = [code("ts", `import { ${symbol} } from '@fuyu-app/plugin'\n\nconst service = cx.service(${symbol})`)];
  if (methods.length) parts.push(code("ts", methods.join("\n\n")));
  if (signals.length) parts.push(`用 \`cx.watch\` 订阅：\n\n${code("ts", signals.join("\n\n"))}`);
  if (types.length) parts.push(folded("请求和返回的类型", code("ts", types.join("\n\n"))));
  return { meta: "", parts };
}

export function serviceReference(lang, group) {
  const contracts = readContracts();
  const listed = SERVICES.filter((item) => item.group === group);
  const rows = listed.map(({ id, title, summary }) => `| [${title}](#${`${title} ${id}`.toLowerCase().replace(/[^\p{L}\p{N}\p{Pc} -]/gu, "").replace(/ /g, "-")}) | \`${id}\` | ${summary} |`);
  const sections = listed.map(({ id, title, summary, guide }) => {
    const service = contracts.get(id);
    const { meta, parts } = lang === "rust" ? rustSection(service) : nodeSection(service);
    const notes = [meta, guide?.[lang] && `用法见[${guide.title}](/docs/next/${lang}/${guide[lang]}/)`].filter(Boolean).join(" · ");
    return [`## ${title} \`${id}\``, summary, notes, ...parts].filter(Boolean).join("\n\n");
  });
  return `| 服务 | 名字 | 做什么 |\n|---|---|---|\n${rows.join("\n")}\n\n${sections.join("\n\n")}`;
}

export function checkServices() {
  const known = new Set(readContracts().keys());
  const listed = new Set(SERVICES.map((item) => item.id));
  return { missing: [...known].filter((id) => !listed.has(id)), extra: [...listed].filter((id) => !known.has(id)) };
}

const camel = (text) => text.replace(/-(\w)/g, (_, letter) => letter.toUpperCase());

export function nodeReference() {
  const nodes = Object.entries(schemas["view.Node"][1]).filter(([tag]) => tag !== "unknown");
  const unknown = nodes.map(([tag]) => tag).filter((tag) => !NODES[tag]);
  if (unknown.length) throw new Error(`no Chinese name for view nodes: ${unknown.join(", ")}`);
  const shorthand = { stack: "view.column(children, props)\nview.row(children, props)", text: "view.text('文字', props)", button: "view.button('文字', act, props)" };
  return nodes.map(([tag, type]) => {
    const schema = schemas[type];
    const fields = schema?.[0] === "object" ? Object.entries(schema[1]).map(([key, value]) => `  ${key}: ${tsType(value)}`).join("\n") : `  ${tsType(schema ?? type)}`;
    return `## ${NODES[tag]} \`${camel(tag)}\`\n\n${code("ts", `${shorthand[tag] ? `${shorthand[tag]}\n\n` : ""}view.${camel(tag)}({\n${fields}\n})`)}`;
  }).join("\n\n");
}
