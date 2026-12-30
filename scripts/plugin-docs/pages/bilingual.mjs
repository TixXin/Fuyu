import { eachLine } from "./markdown.mjs";

const hasHan = (text) => /\p{Script=Han}/u.test(text);
const withoutCode = (text) => text.replace(/`[^`]*`/g, "").replace(/\]\([^)]*\)/g, "]");

function chineseHalf(text) {
  const parts = text.split(/\s*(?:。\s*)?\/\s+(?=[A-Z`])/);
  if (parts.length === 1) return text;
  let kept = parts.length;
  while (kept > 1 && !hasHan(withoutCode(parts[kept - 1]))) kept -= 1;
  if (kept === parts.length) return text;
  const cut = parts.slice(kept).join("").length;
  const at = text.length - cut;
  const slash = text.lastIndexOf("/", at);
  return text.slice(0, slash).trimEnd();
}

const isEnglish = (paragraph) => {
  const bare = withoutCode(paragraph);
  return !hasHan(bare) && (bare.match(/[A-Za-z]{2,}/g) ?? []).length >= 4;
};

export function chineseOnly(text) {
  const blocks = [];
  let block = [];
  let code = false;
  const flush = () => {
    if (block.length) blocks.push({ code, text: block.join("\n") });
    block = [];
  };
  eachLine(text, (line, _, inCode) => {
    if (inCode !== code) {
      flush();
      code = inCode;
    }
    if (!inCode && line === "") {
      flush();
      return;
    }
    block.push(line);
  });
  flush();
  return blocks
    .filter((item) => item.code || !(isEnglish(item.text) && !/^\s*[|<#]/.test(item.text)))
    .map((item) => (item.code ? item.text : item.text.split("\n").map((line) => {
      if (line.startsWith("|")) return line.split(/(?<!\\)\|/).map((cell) => (cell.trim() ? ` ${chineseHalf(cell.trim())} ` : cell)).join("|");
      return chineseHalf(line);
    }).join("\n")))
    .join("\n\n");
}
