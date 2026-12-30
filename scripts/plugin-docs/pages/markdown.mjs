import { posix } from "node:path";

export const slugOf = (text) => text.toLowerCase().replace(/[^\p{L}\p{M}\p{N}\p{Pc} -]/gu, "").replace(/ /g, "-");

export const plainHeading = (text) => text.replace(/\[([^\]]*)\]\([^)]*\)/g, "$1").replace(/[`*]/g, "").trim();

export function eachLine(text, visit) {
  let fence = "";
  return text.split("\n").map((line, index) => {
    const mark = line.match(/^\s*(`{3,}|~{3,})/)?.[1];
    const inFence = Boolean(fence);
    if (mark && !fence) fence = mark;
    else if (mark && fence && mark.startsWith(fence)) fence = "";
    return visit(line, index, inFence || Boolean(mark));
  });
}

export function headingsOf(text) {
  const seen = new Map();
  const found = [];
  eachLine(text, (line, index, code) => {
    const match = code ? null : line.match(/^(#{1,6})\s+(.+?)\s*$/);
    if (!match) return;
    const title = plainHeading(match[2]);
    const base = slugOf(title);
    const count = seen.get(base) ?? 0;
    seen.set(base, count + 1);
    found.push({ depth: match[1].length, raw: match[2], title, slug: count ? `${base}-${count}` : base, line: index });
  });
  return found;
}

export function sectionsOf(text) {
  const lines = text.split("\n");
  const headings = headingsOf(text);
  return headings.map((heading, index) => {
    const end = headings.slice(index + 1).find((next) => next.depth <= heading.depth)?.line ?? lines.length;
    const firstChild = headings[index + 1]?.line < end ? headings[index + 1].line : end;
    return { ...heading, end, firstChild };
  });
}

export function shiftHeadings(text, by) {
  if (!by) return text;
  return eachLine(text, (line, _, code) => (code ? line : line.replace(/^(#{1,6})(?=\s)/, (marks) => "#".repeat(Math.min(6, Math.max(2, marks.length + by)))))).join("\n");
}

export function mapLinks(text, change) {
  const rewrite = (part) => part.replace(/\]\(([^)\s]+)((?:\s+"[^"]*")?)\)/g, (whole, url, title) => {
    const next = change(url);
    return next === null ? whole : `](${next}${title})`;
  });
  return eachLine(text, (line, _, code) => (code ? line : rewrite(line))).join("\n");
}

export function resolvePath(from, target) {
  const [path, hash = ""] = target.split("#");
  const file = path ? posix.normalize(posix.join(posix.dirname(from), decodeURI(path))) : from;
  return { file, hash: decodeURIComponent(hash) };
}

export function languageLines(text) {
  let block = "";
  let opened = false;
  return eachLine(text, (line, _, code) => {
    const open = code ? null : line.match(/^<!-- only:(\w+) -->$/);
    const label = opened && /^\*\*(Rust|Node)\*\*$/.test(line);
    opened = Boolean(open);
    if (open) block = open[1];
    else if (!code && line === "<!-- /only -->") block = "";
    else return label ? "drop" : block;
    return "drop";
  });
}
