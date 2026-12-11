import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, relative, sep } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import ts from "typescript";
import { DESKTOP_UI_DIR, isOtherAppDir } from "./app-dirs.mjs";

const ROOT_DIR = DESKTOP_UI_DIR;

function getAttr(opening, name, sf) {
  for (const prop of opening.attributes.properties) {
    if (ts.isJsxAttribute(prop) && prop.name.getText(sf) === name) return prop;
  }
  return null;
}

function hasSpread(opening) {
  return opening.attributes.properties.some((prop) => ts.isJsxSpreadAttribute(prop));
}

function attrStaticValue(attr) {
  if (!attr || !attr.initializer) return null;
  if (ts.isStringLiteral(attr.initializer)) return attr.initializer.text;
  if (ts.isJsxExpression(attr.initializer) && attr.initializer.expression && ts.isStringLiteral(attr.initializer.expression)) {
    return attr.initializer.expression.text;
  }
  return null;
}

function isAriaHidden(opening, sf) {
  const attr = getAttr(opening, "aria-hidden", sf);
  if (!attr) return false;
  if (!attr.initializer) return true;
  if (ts.isStringLiteral(attr.initializer)) return attr.initializer.text === "true";
  if (ts.isJsxExpression(attr.initializer) && attr.initializer.expression) {
    return attr.initializer.expression.kind === ts.SyntaxKind.TrueKeyword;
  }
  return false;
}

function isNegativeTabIndex(opening, sf) {
  const attr = getAttr(opening, "tabIndex", sf);
  if (!attr?.initializer || !ts.isJsxExpression(attr.initializer) || !attr.initializer.expression) return false;
  const expr = attr.initializer.expression;
  return ts.isPrefixUnaryExpression(expr) && expr.operator === ts.SyntaxKind.MinusToken && ts.isNumericLiteral(expr.operand) && expr.operand.text === "1";
}

function isIconElement(node, sf) {
  const tag = ts.isJsxSelfClosingElement(node)
    ? node.tagName.getText(sf)
    : ts.isJsxElement(node)
      ? node.openingElement.tagName.getText(sf)
      : "";
  if (tag === "svg") return true;
  if (/^[A-Z]/.test(tag) && !/(Text|Label|Title|Name|Keys|Badge|Caption|Counter|Clock|Value)$/.test(tag)) {
    const opening = ts.isJsxSelfClosingElement(node) ? node : node.openingElement;
    if (isAriaHidden(opening, sf) || getAttr(opening, "size", sf) || getAttr(opening, "strokeWidth", sf)) return true;
  }
  return false;
}

function hasVisibleText(children, sf) {
  for (const child of children) {
    if (ts.isJsxText(child)) {
      if (child.getText(sf).replace(/\s+/g, "").length > 0) return true;
    } else if (ts.isJsxExpression(child)) {
      if (!child.expression) continue;
      if (ts.isJsxElement(child.expression) || ts.isJsxSelfClosingElement(child.expression)) {
        if (!isIconElement(child.expression, sf)) return true;
      } else {
        return true;
      }
    } else if (ts.isJsxSelfClosingElement(child)) {
      if (isAriaHidden(child, sf) || isIconElement(child, sf)) continue;
      if (child.tagName.getText(sf) === "img") {
        const alt = attrStaticValue(getAttr(child, "alt", sf));
        if (alt && alt.trim()) return true;
        continue;
      }
      return true;
    } else if (ts.isJsxElement(child)) {
      if (isAriaHidden(child.openingElement, sf) || isIconElement(child, sf)) continue;
      if (hasVisibleText(child.children, sf)) return true;
    } else if (ts.isJsxFragment(child)) {
      if (hasVisibleText(child.children, sf)) return true;
    }
  }
  return false;
}

export function scanTsx(file, source) {
  const sf = ts.createSourceFile(file, source, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
  const hits = [];
  const lineOf = (pos) => sf.getLineAndCharacterOfPosition(pos).line + 1;

  function visit(node) {
    if (ts.isJsxElement(node) && node.openingElement.tagName.getText(sf) === "button") {
      const opening = node.openingElement;
      const decorative = isAriaHidden(opening, sf) && isNegativeTabIndex(opening, sf);
      const hasName = Boolean(getAttr(opening, "aria-label", sf) || getAttr(opening, "aria-labelledby", sf) || hasSpread(opening));
      if (!decorative && !hasName && !hasVisibleText(node.children, sf)) {
        hits.push({ line: lineOf(opening.getStart(sf)), kind: "icon-button-no-label", text: "<button> with icon only is missing aria-label" });
      }
    }

    if (ts.isJsxSelfClosingElement(node) && node.tagName.getText(sf) === "input") {
      const type = attrStaticValue(getAttr(node, "type", sf));
      const hasLabel = Boolean(getAttr(node, "aria-label", sf) || getAttr(node, "aria-labelledby", sf) || getAttr(node, "id", sf) || hasSpread(node));
      if (type === "range" && !hasLabel) {
        hits.push({ line: lineOf(node.getStart(sf)), kind: "slider-missing-aria", text: "<input type=\"range\"> is missing aria-label, aria-labelledby, or id" });
      }
      if (attrStaticValue(getAttr(node, "role", sf)) === "switch" && !getAttr(node, "aria-checked", sf) && !getAttr(node, "checked", sf) && !hasSpread(node)) {
        hits.push({ line: lineOf(node.getStart(sf)), kind: "switch-missing-aria", text: "<input role=\"switch\"> is missing checked or aria-checked" });
      }
    }

    if (ts.isJsxOpeningElement(node) || ts.isJsxSelfClosingElement(node)) {
      const tag = node.tagName.getText(sf);
      const role = attrStaticValue(getAttr(node, "role", sf));
      if (role === "switch" && tag !== "input" && !getAttr(node, "aria-checked", sf) && !hasSpread(node)) {
        hits.push({ line: lineOf(node.getStart(sf)), kind: "switch-missing-aria", text: `<${tag} role="switch"> is missing aria-checked` });
      }
      if (role === "slider" && !hasSpread(node)) {
        const hasValNow = Boolean(getAttr(node, "aria-valuenow", sf));
        const hasLabel = Boolean(getAttr(node, "aria-label", sf) || getAttr(node, "aria-labelledby", sf));
        if (!hasValNow || !hasLabel) {
          hits.push({ line: lineOf(node.getStart(sf)), kind: "slider-missing-aria", text: `<${tag} role="slider"> requires aria-valuenow and aria-label/aria-labelledby` });
        }
      }
    }

    ts.forEachChild(node, visit);
  }

  visit(sf);
  return hits;
}

export function scanCss(source) {
  const stripped = source.replace(/\/\*[\s\S]*?\*\//g, "");
  if (!/outline\s*:\s*(none|0)\b/.test(stripped)) return [];
  if (/:focus-visible\b/.test(stripped)) return [];
  const lines = source.split(/\r?\n/);
  const line = Math.max(1, lines.findIndex((text) => /outline\s*:\s*(none|0)\b/.test(text)) + 1);
  return [{ line, kind: "css-no-focus-visible", text: "suppresses outline without defining a :focus-visible ring" }];
}

export function scanSource(file, source) {
  if (file.endsWith(".tsx")) return scanTsx(file, source);
  if (file.endsWith(".css")) return scanCss(source);
  return [];
}

function collectFiles(dir, root, out = []) {
  if (!existsSync(dir)) return out;
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (entry.name === "node_modules" || entry.name === "dist") continue;
    const full = join(dir, entry.name);
    if (entry.isDirectory() && isOtherAppDir(relative(root, full))) continue;
    if (entry.isDirectory()) collectFiles(full, root, out);
    else if (entry.name.endsWith(".tsx") || entry.name.endsWith(".css")) {
      out.push(relative(root, full).split(sep).join("/"));
    }
  }
  return out;
}

export function compare(counts, allowlist) {
  const problems = [];
  for (const [file, count] of Object.entries(counts)) {
    const allowed = allowlist[file] ?? 0;
    if (count > allowed) problems.push(`${file}: ${count} a11y issue(s), ${allowed} allowed`);
    else if (count < allowed) problems.push(`${file}: now ${count} issue(s); lower its allowlist entry from ${allowed} (run with --update)`);
  }
  for (const [file, allowed] of Object.entries(allowlist)) {
    if (!(file in counts) && allowed > 0) problems.push(`${file}: no issues left; remove its allowlist entry (run with --update)`);
  }
  return problems;
}

function main() {
  const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
  const allowlistPath = join(root, "scripts", "check", "a11y-allowlist.json");
  const allowlistFile = JSON.parse(readFileSync(allowlistPath, "utf8"));
  const counts = {};
  const details = {};
  for (const file of collectFiles(join(root, ROOT_DIR), root)) {
    const hits = scanSource(file, readFileSync(join(root, file), "utf8"));
    if (hits.length > 0) {
      counts[file] = hits.length;
      details[file] = hits;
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
    console.error(`[check:a11y] ${problem}`);
    const file = problem.split(":")[0];
    for (const { line, kind, text } of (details[file] ?? []).slice(0, 8)) {
      console.error(`    ${file}:${line} [${kind}] ${text}`);
    }
  }
  if (problems.length === 0) console.log(`[check:a11y] ${Object.keys(counts).length} allowlisted file(s); no new a11y or :focus-visible gaps.`);
  process.exit(problems.length === 0 ? 0 : 1);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) main();
