import { SEAM_TITLES, SERVICE_GROUPS, SLOT_TITLES } from "./v3-words.mjs";

const cells = (line) => line.split(/(?<!\\)\|/).slice(1, -1).map((cell) => cell.trim().replaceAll("\\|", "|"));

export function splitOutside(text, mark) {
  const parts = [];
  let depth = 0;
  let code = false;
  let from = 0;
  for (let i = 0; i < text.length; i += 1) {
    const letter = text[i];
    if (letter === "`") code = !code;
    if (code) continue;
    if ("（([{「".includes(letter)) depth += 1;
    if ("）)]}」".includes(letter)) depth -= 1;
    if (letter === mark && depth <= 0) {
      parts.push(text.slice(from, i).trim());
      from = i + 1;
    }
  }
  return [...parts, text.slice(from).trim()].filter(Boolean);
}

const members = (cell) => (/^无?$/.test(cell) ? [] : splitOutside(cell, "、"));
const sentence = (text) => text.replace(/[。；]?$/, "。");

function explain(text) {
  const [first, ...rest] = splitOutside(text, "；").flatMap((part) => splitOutside(part, "。"));
  return [sentence(first), rest.map((part) => `- ${sentence(part)}`).join("\n")].filter(Boolean).join("\n\n");
}

const anchor = (heading) => heading.toLowerCase().replace(/[^\p{L}\p{M}\p{N}\p{Pc} -]/gu, "").replace(/ /g, "-");

function sinceTable(source) {
  const since = new Map();
  const section = source.sections.find((item) => item.title === "各接口从哪版浮屿开始有");
  for (const line of source.lines.slice(section.line, section.end)) {
    if (!/^\| \d/.test(line)) continue;
    const [version, ...rest] = cells(line);
    for (const [name] of rest.join(" ").matchAll(/`[^`]+`/g)) if (!since.has(name.slice(1, -1))) since.set(name.slice(1, -1), version);
  }
  return since;
}

function chapter(source, number) {
  return source.sections.find((section) => section.depth === 2 && section.title.startsWith(`${number}、`));
}

function tableIn(source, section) {
  const lines = source.lines.slice(section.line, section.end);
  const from = lines.findIndex((line) => line.startsWith("|"));
  const length = lines.slice(from).findIndex((line) => !line.startsWith("|"));
  return { rows: lines.slice(from + 2, from + length).map(cells), before: lines.slice(1, from).join("\n").trim(), after: lines.slice(from + length).join("\n").trim() };
}

function supplements(text) {
  const extras = new Map();
  const loose = [];
  const experimental = [];
  let target = loose;
  let code = false;
  for (const line of text.split("\n")) {
    const start = !code && line.match(/^(?:\*\*)?`([a-z][\w.-]*\/v\d+)`/);
    if (line.startsWith("```")) code = !code;
    if (!code && line.startsWith("**实验接口")) target = experimental;
    else if (start) {
      if (!extras.has(start[1])) extras.set(start[1], []);
      target = extras.get(start[1]);
      target.push("");
    } else if (!code && line && !/^[-\s|`]/.test(line) && target !== experimental) target = loose;
    target.push(line);
  }
  return { extras, loose: loose.join("\n").trim(), experimental: experimental.join("\n").replace(/\n-{3,}\s*$/, "").trim() };
}

export function readServices(source) {
  const { rows, before, after } = tableIn(source, chapter(source, "一"));
  const since = sinceTable(source);
  const { extras, loose, experimental } = supplements(after.replace(/\n-{3,}\s*$/, ""));
  const services = new Map(rows.map(([name, symbol, provider, methods, events, notes]) => {
    const id = name.replaceAll("`", "");
    return [id, { id, symbol: symbol.replaceAll("`", ""), provider, methods: members(methods), events: members(events), notes, since: since.get(id), extra: (extras.get(id) ?? []).join("\n").trim() }];
  }));
  return { services, before, loose, experimental, orphans: [...extras.keys()].filter((id) => !services.has(id)) };
}

export function checkV3Services(source) {
  const known = readServices(source).services;
  const listed = SERVICE_GROUPS.flatMap((group) => Object.keys(group.services));
  return { missing: [...known.keys()].filter((id) => !listed.includes(id)), extra: listed.filter((id) => !known.has(id)) };
}

export function serviceGroupPage(source, group) {
  const { services } = readServices(source);
  const listed = Object.entries(group.services).map(([id, title]) => ({ title, ...services.get(id), heading: `${title} \`${id}\`` }));
  const rows = listed.map((item) => `| [${item.title}](#${anchor(`${item.title} ${item.id}`)}) | \`${item.id}\` | ${item.since ?? ""} |`);
  const sections = listed.map((item) => {
    const facts = [`由 ${item.provider} 提供`, item.since && `浮屿 ${item.since} 起`].filter(Boolean).join(" · ");
    const calls = item.methods.length ? `**方法**\n\n${item.methods.map((method) => `- ${method}`).join("\n")}` : "";
    const events = item.events.length ? `**事件**：${item.events.join("、")}` : "";
    return [`## ${item.heading}`, facts, `\`\`\`ts\nimport { ${item.symbol} } from "fuyu-plugin/services";\n\nconst service = ctx.services.get(${item.symbol});\n\`\`\``, explain(item.notes), calls, events, item.extra && `### ${item.title}：细则\n\n${item.extra}`].filter(Boolean).join("\n\n");
  });
  return `| 服务 | 名字 | 从哪版浮屿开始有 |\n|---|---|---|\n${rows.join("\n")}\n\n${sections.join("\n\n")}`;
}

export function servicesOverview(source, urlOf) {
  const { before } = readServices(source);
  const table = SERVICE_GROUPS.map((group) => `| [${group.title}](${urlOf(group.slug)}) | ${Object.entries(group.services).map(([id, title]) => `${title} \`${id}\``).join("、")} |`);
  return `${before}\n\n## 按用途找服务\n\n| 分类 | 有哪些 |\n|---|---|\n${table.join("\n")}`;
}

export const looseNotes = (source) => readServices(source).loose;
export const experimentalServices = (source) => readServices(source).experimental;

export function slotsOverview(source) {
  const { rows, before } = tableIn(source, chapter(source, "三"));
  const since = sinceTable(source);
  const known = rows.map(([name]) => name.replaceAll("`", ""));
  const unnamed = known.filter((id) => !SLOT_TITLES[id]);
  if (unnamed.length) throw new Error(`no Chinese name for slots: ${unnamed.join(", ")}`);
  const list = rows.map(([name, window, , limit]) => `| [${SLOT_TITLES[name.replaceAll("`", "")]}](#${anchor(`${SLOT_TITLES[name.replaceAll("`", "")]} ${name.replaceAll("`", "")}`)}) | ${name} | ${window} | ${limit} |`);
  const sections = rows.map(([name, window, kind, limit, meta, use]) => {
    const id = name.replaceAll("`", "");
    return [`## ${SLOT_TITLES[id]} \`${id}\``, [`窗口：${window}`, `每个插件最多 ${limit}`, kind.includes("single") && "只显示一个", since.get(id) && `浮屿 ${since.get(id)} 起`].filter(Boolean).join(" · "), meta && meta !== "无" ? `能写的字段：${meta}` : "", explain(use)].filter(Boolean).join("\n\n");
  });
  return `${before}\n\n| 位置 | 插槽名 | 窗口 | 每个插件最多 |\n|---|---|---|---|\n${list.join("\n")}\n\n${sections.join("\n\n")}`;
}

export function seamsPage(source) {
  const { rows, before, after } = tableIn(source, chapter(source, "二"));
  const sections = rows.map(([, inject, accessor, notes]) => {
    const id = inject.replaceAll("`", "");
    if (!SEAM_TITLES[id]) throw new Error(`no Chinese name for seam ${id}`);
    return `## ${SEAM_TITLES[id]} \`${id}\`\n\n登记：${accessor}\n\n${explain(notes)}`;
  });
  return [before, sections.join("\n\n"), after.replace(/\n?-{3,}\s*$/, "").trim()].filter(Boolean).join("\n\n");
}
