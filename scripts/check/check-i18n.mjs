import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, relative, sep } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import ts from "typescript";
import { DESKTOP_UI_DIR, isOtherAppDir } from "./app-dirs.mjs";

const ROOTS = [DESKTOP_UI_DIR, "plugins/v3/official"];
const CJK = /[\u4e00-\u9fff]/;
const EN_PHRASE = /[A-Za-z]{2,}\s+(?:[A-Za-z]+\s+)*[A-Za-z]{2,}/;
const UI_ATTRS = new Set([
  "aria-label",
  "title",
  "placeholder",
  "alt",
  "label",
  "description",
  "tooltip",
  "prompt",
  "emptyText",
  "heading",
  "subtitle",
  "badge",
  "confirmLabel",
  "cancelLabel",
]);
const COMMON_EN_UI_WORDS = new Set([
  "add",
  "apply",
  "back",
  "cancel",
  "clear",
  "close",
  "confirm",
  "continue",
  "copy",
  "create",
  "date",
  "delete",
  "disable",
  "dismiss",
  "done",
  "edit",
  "enable",
  "error",
  "export",
  "failed",
  "filter",
  "import",
  "loading",
  "next",
  "none",
  "open",
  "paste",
  "previous",
  "refresh",
  "reload",
  "remove",
  "rename",
  "reset",
  "retry",
  "save",
  "saved",
  "saving",
  "search",
  "select",
  "send",
  "settings",
  "skip",
  "start",
  "stop",
  "submit",
  "today",
  "tomorrow",
  "unknown",
  "untitled",
  "update",
  "yesterday",
]);
const KNOWN_NON_TRANSLATABLE = new Set([
  "AI Agent",
  "Claude Code",
  "GitHub Issues",
  "Access Key ID",
  "Secret Access Key",
  "Nextcloud WebDAV",
  "OneDrive / iCloud Drive",
  "bug, help wanted",
  "fuyu-plugin",
  "example.com",
]);

function isI18nFile(file) {
  return file.startsWith("src/desktop/ui/i18n/sections/") || /^plugins\/v3\/official\/[^/]+\/src\/(text|i18n|copy|strings)\.ts$/.test(file);
}

function looksTechnicalOrBrand(text) {
  const clean = text.trim();
  if (!clean) return true;
  if (KNOWN_NON_TRANSLATABLE.has(clean)) return true;
  if (/^https?:\/\//.test(clean)) return true;
  if (/^fuyu-plugin\b/.test(clean)) return true;
  if (/\.(app|exe|com|org|dev|io|local)\b/i.test(clean)) return true;
  if (/^(?:CPU|GPU)\b/.test(clean)) return true;
  if (/^\S+\s+(?:GB|MB|KB|ms|px|Wh|W|%|km\/h|m\/s|mph)\b/.test(clean)) return true;
  return false;
}

function isHardcodedEnglishUi(text) {
  const clean = text.trim();
  if (!clean || CJK.test(clean) || looksTechnicalOrBrand(clean)) return false;
  if (EN_PHRASE.test(clean)) return true;
  const word = clean.replace(/[….,!?:]+$/, "").toLowerCase();
  return COMMON_EN_UI_WORDS.has(word);
}

function templateStaticText(expr) {
  return [expr.head.text, ...expr.templateSpans.map((span) => span.literal.text)].join(" ").replace(/\s+/g, " ").trim();
}

function collectLiterals(node, out = []) {
  if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node) || ts.isTemplateHead(node) || ts.isTemplateMiddle(node) || ts.isTemplateTail(node)) {
    out.push(node.text);
    return out;
  }
  ts.forEachChild(node, (child) => collectLiterals(child, out));
  return out;
}

function scanJsxFile(file, sf) {
  const hits = [];
  const lineOf = (pos) => sf.getLineAndCharacterOfPosition(pos).line + 1;

  function checkExpr(expr, kindPrefix) {
    if (!expr) return;
    if (ts.isStringLiteral(expr) || ts.isNoSubstitutionTemplateLiteral(expr)) {
      const text = expr.text.trim();
      if (CJK.test(text)) hits.push({ line: lineOf(expr.getStart(sf)), kind: `${kindPrefix}-cjk`, text });
      else if (isHardcodedEnglishUi(text)) hits.push({ line: lineOf(expr.getStart(sf)), kind: `${kindPrefix}-en`, text });
    } else if (ts.isTemplateExpression(expr)) {
      const text = templateStaticText(expr);
      if (CJK.test(text)) hits.push({ line: lineOf(expr.getStart(sf)), kind: `${kindPrefix}-cjk`, text: expr.getText(sf) });
      else if (isHardcodedEnglishUi(text)) hits.push({ line: lineOf(expr.getStart(sf)), kind: `${kindPrefix}-en`, text: expr.getText(sf) });
    } else if (ts.isConditionalExpression(expr)) {
      checkExpr(expr.whenTrue, kindPrefix);
      checkExpr(expr.whenFalse, kindPrefix);
    } else if (
      ts.isBinaryExpression(expr) &&
      (expr.operatorToken.kind === ts.SyntaxKind.BarBarToken ||
        expr.operatorToken.kind === ts.SyntaxKind.QuestionQuestionToken ||
        expr.operatorToken.kind === ts.SyntaxKind.AmpersandAmpersandToken)
    ) {
      checkExpr(expr.left, kindPrefix);
      checkExpr(expr.right, kindPrefix);
    }
  }

  function visit(node) {
    if (ts.isJsxText(node)) {
      const text = node.getText(sf).replace(/\s+/g, " ").trim();
      if (CJK.test(text)) hits.push({ line: lineOf(node.getStart(sf)), kind: "jsx-cjk", text });
      else if (isHardcodedEnglishUi(text)) hits.push({ line: lineOf(node.getStart(sf)), kind: "jsx-en", text });
      return;
    }
    if (ts.isJsxExpression(node) && node.parent && (ts.isJsxElement(node.parent) || ts.isJsxFragment(node.parent))) {
      checkExpr(node.expression, "jsx");
    }
    if (ts.isJsxAttribute(node)) {
      const name = node.name.getText(sf);
      if (UI_ATTRS.has(name) && node.initializer) {
        if (ts.isStringLiteral(node.initializer)) {
          const text = node.initializer.text.trim();
          if (CJK.test(text)) hits.push({ line: lineOf(node.initializer.getStart(sf)), kind: "attr-cjk", text: `${name}=${JSON.stringify(text)}` });
          else if (isHardcodedEnglishUi(text)) hits.push({ line: lineOf(node.initializer.getStart(sf)), kind: "attr-en", text: `${name}=${JSON.stringify(text)}` });
        } else if (ts.isJsxExpression(node.initializer)) {
          checkExpr(node.initializer.expression, "attr");
        }
      }
    }
    ts.forEachChild(node, visit);
  }

  visit(sf);
  return hits;
}

function scanI18nFile(sf) {
  const hits = [];
  const lineOf = (pos) => sf.getLineAndCharacterOfPosition(pos).line + 1;
  let zhNode = null;
  let enNode = null;

  function locate(node) {
    if (ts.isVariableDeclaration(node) && ts.isIdentifier(node.name) && node.initializer) {
      if ((node.name.text === "zhCN" || node.name.text === "zh" || node.name.text === "ZH") && !zhNode) zhNode = node.initializer;
      if ((node.name.text === "en" || node.name.text === "EN") && !enNode) enNode = node.initializer;
    }
    if (ts.isPropertyAssignment(node) && ts.isObjectLiteralExpression(node.initializer)) {
      const name = ts.isIdentifier(node.name) || ts.isStringLiteral(node.name) ? node.name.text : "";
      if ((name === "zh-CN" || name === "zh") && !zhNode) zhNode = node.initializer;
      if (name === "en" && !enNode) enNode = node.initializer;
    }
    ts.forEachChild(node, locate);
  }

  locate(sf);

  function scanZh(node, path = "") {
    if (ts.isObjectLiteralExpression(node)) {
      for (const prop of node.properties) {
        if (!ts.isPropertyAssignment(prop)) continue;
        const key = ts.isIdentifier(prop.name) || ts.isStringLiteral(prop.name) ? prop.name.text : prop.name.getText(sf);
        scanZh(prop.initializer, path ? `${path}.${key}` : key);
      }
      return;
    }
    if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) {
      const text = node.text.trim();
      if (EN_PHRASE.test(text) && !CJK.test(text) && !looksTechnicalOrBrand(text)) {
        hits.push({ line: lineOf(node.getStart(sf)), kind: "zh-en", text: `${path}: ${text.slice(0, 72)}` });
      }
      return;
    }
    if (ts.isArrowFunction(node)) {
      const joined = collectLiterals(node.body).join(" ").trim();
      if (EN_PHRASE.test(joined) && !CJK.test(joined) && !looksTechnicalOrBrand(joined)) {
        hits.push({ line: lineOf(node.getStart(sf)), kind: "zh-en", text: `${path}: ${joined.slice(0, 72)}` });
      }
    }
  }

  function scanEn(node, path = "") {
    if (ts.isObjectLiteralExpression(node)) {
      for (const prop of node.properties) {
        if (!ts.isPropertyAssignment(prop)) continue;
        const key = ts.isIdentifier(prop.name) || ts.isStringLiteral(prop.name) ? prop.name.text : prop.name.getText(sf);
        scanEn(prop.initializer, path ? `${path}.${key}` : key);
      }
      return;
    }
    if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) {
      if (CJK.test(node.text)) {
        hits.push({ line: lineOf(node.getStart(sf)), kind: "en-cjk", text: `${path}: ${node.text.slice(0, 72)}` });
      }
      return;
    }
    if (ts.isArrowFunction(node)) {
      const joined = collectLiterals(node.body).join(" ").trim();
      if (CJK.test(joined)) {
        hits.push({ line: lineOf(node.getStart(sf)), kind: "en-cjk", text: `${path}: ${joined.slice(0, 72)}` });
      }
    }
  }

  if (zhNode) scanZh(zhNode);
  if (enNode) scanEn(enNode);
  return hits;
}

export function scanSource(file, source) {
  const normalized = file.split(sep).join("/");
  if (isI18nFile(normalized)) {
    const sf = ts.createSourceFile(normalized, source, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
    return scanI18nFile(sf);
  }
  if (normalized.endsWith(".tsx")) {
    const sf = ts.createSourceFile(normalized, source, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
    return scanJsxFile(normalized, sf);
  }
  return [];
}

function collectFiles(dir, root, out = []) {
  if (!existsSync(dir)) return out;
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (entry.name === "node_modules" || entry.name === "dist" || entry.name === "shots") continue;
    const full = join(dir, entry.name);
    if (entry.isDirectory() && isOtherAppDir(relative(root, full))) continue;
    if (entry.isDirectory()) collectFiles(full, root, out);
    else if ((entry.name.endsWith(".tsx") || entry.name.endsWith(".ts")) && !entry.name.endsWith(".d.ts")) {
      const rel = relative(root, full).split(sep).join("/");
      if (rel.endsWith(".tsx") || isI18nFile(rel)) out.push(rel);
    }
  }
  return out;
}

export function compare(counts, allowlist) {
  const problems = [];
  for (const [file, count] of Object.entries(counts)) {
    const allowed = allowlist[file] ?? 0;
    if (count > allowed) problems.push(`${file}: ${count} i18n issue(s), ${allowed} allowed`);
    else if (count < allowed) problems.push(`${file}: now ${count} issue(s); lower its allowlist entry from ${allowed} (run with --update)`);
  }
  for (const [file, allowed] of Object.entries(allowlist)) {
    if (!(file in counts) && allowed > 0) problems.push(`${file}: no issues left; remove its allowlist entry (run with --update)`);
  }
  return problems;
}

function main() {
  const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
  const allowlistPath = join(root, "scripts", "check", "i18n-allowlist.json");
  const allowlistFile = JSON.parse(readFileSync(allowlistPath, "utf8"));
  const counts = {};
  const details = {};
  for (const base of ROOTS) {
    for (const file of collectFiles(join(root, base), root)) {
      const hits = scanSource(file, readFileSync(join(root, file), "utf8"));
      if (hits.length > 0) {
        counts[file] = hits.length;
        details[file] = hits;
      }
    }
  }
  if (process.argv.includes("--update")) {
    const next = {};
    for (const [file, count] of Object.entries(counts)) {
      const allowed = allowlistFile.files[file] ?? 0;
      if (allowed > 0) next[file] = Math.min(count, allowed);
    }
    allowlistFile.files = Object.fromEntries(Object.entries(next).sort(([a], [b]) => a.localeCompare(b)));
    writeFileSync(allowlistPath, `${JSON.stringify(allowlistFile, null, 2)}\n`);
  }
  const problems = compare(counts, allowlistFile.files);
  for (const problem of problems) {
    console.error(`[check:i18n] ${problem}`);
    const file = problem.split(":")[0];
    for (const { line, kind, text } of (details[file] ?? []).slice(0, 8)) {
      console.error(`    ${file}:${line} [${kind}] ${text}`);
    }
  }
  if (problems.length === 0) console.log(`[check:i18n] ${Object.keys(counts).length} allowlisted file(s); no new hardcoded or untranslated UI strings.`);
  process.exit(problems.length === 0 ? 0 : 1);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) main();
