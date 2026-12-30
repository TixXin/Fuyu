import { eachLine, slugOf } from "./markdown.mjs";

const NAMES = { rust: "Rust", node: "Node" };
const OTHER = { rust: "node", node: "rust" };
const FOREIGN_CODE = { rust: /^(?:ts|js|typescript|javascript)$/, node: /^rust$/ };
const FOREIGN_WORDS = {
  rust: /bigint|Uint8Array|parseWire|@fuyu-app\/|V1\.events|import type|=> |await \w+\.|cx\.env\.|points\.Window|generated\/services\.d\.ts|\{ kind: '|\| \{ \w+: /,
  node: /Caller\b|FakeDialog|\w::\w|Cargo\.toml/,
};
const ABOUT_BOTH = /那边|到了|发来|都行|都能|指南的|写的都|不写就|换成|那一套/;

const cellsOf = (line) => line.split(/(?<!\\)\|/).slice(1, -1);

function oneColumn(lines, lang) {
  const head = cellsOf(lines[0]);
  const about = (name) => head.map((cell, index) => (new RegExp(`(?:^|\\s)${name}(?:\\s|$)`).test(cell) ? index : -1)).filter((index) => index >= 0);
  const foreign = about(NAMES[OTHER[lang]]);
  const own = about(NAMES[lang]);
  if (!foreign.length || !own.length) return lines;
  return lines.map((line, row) => {
    const cells = cellsOf(line).filter((_, index) => !foreign.includes(index));
    const kept = row ? cells : cells.map((cell) => cell.replace(new RegExp(`${NAMES[lang]}\\s*(?:插件的?)?\\s*`), "").replace(/^\s*$/, " 写法 "));
    return `|${kept.join("|")}|`;
  });
}

function withoutForeign(text, lang) {
  const other = NAMES[OTHER[lang]];
  const mine = NAMES[lang];
  const starts = new RegExp(`^(?:\\*\\*)?\\[?${other}(?:\\s|\\*\\*)`);
  const clauseStarts = new RegExp(`^(?:或\\s*|在\\s*)?${other}\\s`);
  const ownClause = new RegExp(`^${mine}\\s|^都`);
  const lead = text.match(/^\s*(?:[-*]\s+|\d+\.\s+)?/)[0];
  const body = text.slice(lead.length)
    .replace(/Rust 的 (`[^`]+`)、Node 的 (`[^`]+`)/g, lang === "rust" ? "$1" : "$2")
    .replace(/看 Rust 的 (`[^`]+`) 或 Node 的 ([^。，]+)/g, lang === "rust" ? "看 $1" : "看 $2");
  const onlyForeign = (sentence) => starts.test(sentence) && !sentence.split("，").some((clause) => clause.startsWith(`${mine} `));
  if (onlyForeign(body.split("。")[0]) && !ABOUT_BOTH.test(body.split("。")[0])) return "";
  const kept = body.split(/(?<=。)(?![）」”])/).flatMap((sentence) => {
    if (ABOUT_BOTH.test(sentence)) return [sentence];
    if (onlyForeign(sentence)) return [];
    let foreign = false;
    const clauses = sentence.split("，");
    const left = clauses.filter((clause) => {
      if (clauseStarts.test(clause)) foreign = true;
      else if (ownClause.test(clause)) foreign = false;
      return !foreign;
    });
    if (!left.length) return [];
    const short = left.length < clauses.length;
    const joined = short ? left.join("，").replace(/([^。；：！？])$/, "$1。").replace(/，都会/g, "，会") : sentence;
    if (FOREIGN_WORDS[lang].test(joined)) return [];
    return [short ? joined.replace(new RegExp(`(^|，)${mine} (?=写|看|用)`, "g"), "$1") : joined];
  });
  const joined = kept.join("").trim();
  return joined ? lead + joined : "";
}

export function oneLanguage(text, lang) {
  if (!lang) return text;
  if (lang === "node") text = text.replace(/Rust 指南的“([^”]+)”/g, (_, title) => `[Rust 那一套的「${title}」](../GUIDE.md#${slugOf(title)})`);
  const blocks = [];
  let block = null;
  const open = (kind, line) => {
    block = { kind, lines: [line] };
    blocks.push(block);
  };
  let fenced = false;
  eachLine(text, (line, _, code) => {
    if (code) {
      if (!fenced) open("code", line);
      else block.lines.push(line);
      fenced = !(fenced && /^\s*(`{3,}|~{3,})\s*$/.test(line));
      return;
    }
    fenced = false;
    const kind = line.startsWith("|") ? "table" : line === "" ? "gap" : /^\s*<|^#{1,6}\s/.test(line) ? "fixed" : "text";
    if (block?.kind === kind && kind === "table") block.lines.push(line);
    else open(kind, line);
  });
  let dropped = false;
  const kept = blocks.filter((item) => {
    if (item.kind === "gap") return true;
    if (item.kind === "code") {
      const name = item.lines[0].match(/^\s*(?:`{3,}|~{3,})(\w*)/)[1];
      const foreign = FOREIGN_CODE[lang].test(name) || (lang === "node" && name === "toml" && /package\.metadata/.test(item.lines.join("\n")));
      const gone = foreign || (dropped && name === "json");
      dropped = false;
      return !gone;
    }
    if (item.kind === "table") item.lines = oneColumn(item.lines, lang);
    dropped = false;
    if (item.kind !== "text") return true;
    const next = withoutForeign(item.lines[0], lang);
    dropped = next === "";
    item.lines = [next];
    return next !== "";
  });
  return kept.map((item) => item.lines.join("\n")).join("\n").replace(/\n{3,}/g, "\n\n");
}
