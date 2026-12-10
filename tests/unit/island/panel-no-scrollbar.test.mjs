import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");

const ISLAND_CSS_ROOTS = [
  "src/desktop/ui/windows/island",
  "src/desktop/ui/windows/side-dock",
  "src/desktop/ui/components/list",
  "src/desktop/ui/components/audio-outputs",
  "src/desktop/ui/features",
];

const NON_ISLAND_FILES = new Set([
  "src/desktop/ui/features/clipboard/ClipboardManager.css",
  "src/desktop/ui/features/clipboard/ClipboardPopup.css",
]);

function walkCss(dir) {
  const out = [];
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      if (entry.name === "settings" || entry.name === "updater") continue;
      out.push(...walkCss(full));
    } else if (entry.name.endsWith(".css")) {
      out.push(full);
    }
  }
  return out.sort();
}

function findVisibleScrollbarIssues(css, file) {
  const code = css.replace(/\/\*[\s\S]*?\*\//g, (m) => m.replace(/[^\n]/g, " "));
  const issues = [];
  const frames = [];
  let selector = "";
  let declaration = "";
  let line = 1;
  let declarationLine = 1;

  const flush = () => {
    const match = declaration.match(/^\s*([a-z-]+)\s*:([\s\S]*)$/i);
    declaration = "";
    if (!match) return;
    const prop = match[1].trim().toLowerCase();
    const rawValue = match[2].trim();
    const value = rawValue.toLowerCase().replace(/\s*!important\s*$/, "").trim();
    const frame = frames[frames.length - 1];
    if (frame && prop === "display" && value === "none") frame.hides = true;
    if (prop === "scrollbar-width" && value !== "none") {
      issues.push(`${file}:${declarationLine} visible "${prop}: ${rawValue}"`);
    } else if (prop === "scrollbar-color") {
      issues.push(`${file}:${declarationLine} visible "${prop}: ${rawValue}"`);
    }
  };

  for (const ch of code) {
    if (ch === "{") {
      const trimmed = selector.trim();
      const hasPart = /::-webkit-scrollbar-(?:thumb|track|button|corner)\b/i.test(trimmed);
      const hasRoot = !hasPart && /::-webkit-scrollbar\b/i.test(trimmed);
      frames.push({ selector: trimmed, line, hasPart, hasRoot, hides: false });
      selector = "";
      declaration = "";
    } else if (ch === "}") {
      flush();
      const frame = frames.pop();
      if (frame?.hasPart) {
        issues.push(`${file}:${frame.line} visible "${frame.selector}"`);
      } else if (frame?.hasRoot && !frame.hides) {
        issues.push(`${file}:${frame.line} "::-webkit-scrollbar" must set "display: none;"`);
      }
      selector = "";
    } else if (ch === ";") {
      if (frames.length > 0) flush();
      selector = "";
    } else if (frames.length > 0) {
      if (!declaration.trim()) declarationLine = line;
      declaration += ch;
      selector += ch;
    } else {
      selector += ch;
    }
    if (ch === "\n") line += 1;
  }

  return issues;
}

test("built-in island panels, side dock, and island popovers never declare visible native scrollbars", () => {
  const issues = [];
  for (const relRoot of ISLAND_CSS_ROOTS) {
    for (const full of walkCss(path.join(ROOT, relRoot))) {
      const rel = path.relative(ROOT, full).split(path.sep).join("/");
      if (NON_ISLAND_FILES.has(rel) || /Settings\.css$/i.test(rel)) continue;
      issues.push(...findVisibleScrollbarIssues(readFileSync(full, "utf8"), rel));
    }
  }
  assert.deepEqual(issues, [], `found visible scrollbar declarations in island CSS:\n${issues.join("\n")}`);
});
