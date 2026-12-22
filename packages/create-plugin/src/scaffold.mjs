import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { checkPluginName, parseRepository } from "@fuyu/plugin-manifest";
import { GITIGNORE, license, packageJson, readme } from "./project.mjs";
import { desktopWidgetSource, desktopWidgetStyles } from "./desktopWidgetTemplate.mjs";
import { TEMPLATES, templateSpec } from "./templates.mjs";
import { findCheckout } from "./versions.mjs";

export const TEMPLATE_DIR = fileURLToPath(new URL("../template/", import.meta.url));
export { TEMPLATES } from "./templates.mjs";
const NAME = /^[a-z0-9](?:[a-z0-9._-]{0,98}[a-z0-9_-])?$/;
const OWNER = /^[A-Za-z0-9](?:[A-Za-z0-9-]{0,37}[A-Za-z0-9])?$/;

export function nameProblem(name) {
  return NAME.test(name) ? null : "lowercase letters, digits, '.', '-' and '_', starting with a letter or digit and not ending in '.'";
}

export function ownerProblem(owner) {
  return OWNER.test(owner) ? null : "a GitHub user or organization name: letters, digits and single '-'";
}

function words(name) {
  const text = name.replace(/[._-]+/g, " ").trim();
  return text.charAt(0).toUpperCase() + text.slice(1);
}

function cssPrefix(name) {
  const ident = name.replace(/[^a-z0-9-]+/g, "-").replace(/-+/g, "-").replace(/^-|-$/g, "");
  return /^[a-z]/.test(ident) ? ident : `plugin-${ident}`;
}

export function normalizeOptions(input = {}) {
  const owner = (input.owner ?? "").trim();
  const ownerIssue = ownerProblem(owner);
  if (ownerIssue) throw new Error(`The owner "${owner}" is not valid: ${ownerIssue}.`);
  const name = (input.name ?? "my-plugin").trim();
  const nameIssue = nameProblem(name);
  if (nameIssue) throw new Error(`The name "${name}" is not valid: ${nameIssue}.`);
  const repository = (input.repository ?? `github:${owner}/${name}`).trim();
  if (!parseRepository(repository)) throw new Error(`The repository "${repository}" does not name a source repository (e.g. github:${owner}/${name}).`);
  const packageName = `@${owner.toLowerCase()}/${name}`;
  const problem = checkPluginName(packageName, repository);
  if (problem) throw new Error(problem.message);
  const en = (input.displayName ?? "").trim() || words(name);
  const zh = (input.displayNameZh ?? "").trim() || en;
  const template = (input.template ?? "island").trim() || "island";
  if (!TEMPLATES.includes(template)) throw new Error(`Unknown template "${template}": use ${TEMPLATES.join(", ")}.`);
  return {
    owner,
    name,
    template,
    packageName,
    repository,
    displayName: { "zh-CN": zh, en },
    description: { "zh-CN": `${zh}：浮屿插件`, en: `${en}: a Fuyu plugin` },
    css: cssPrefix(name),
    checkout: findCheckout(input.fuyu, { standalone: Boolean(input.standalone) }),
    ...(input.sdkVersion ? { sdkVersion: input.sdkVersion } : {}),
    dir: resolve(input.dir ?? name),
  };
}

function templateFiles(dir = TEMPLATE_DIR) {
  const walk = (folder) =>
    readdirSync(folder, { withFileTypes: true })
      .sort((a, b) => a.name.localeCompare(b.name))
      .flatMap((entry) => (entry.isDirectory() ? walk(join(folder, entry.name)) : [join(folder, entry.name)]));
  return walk(dir).map((file) => [relative(dir, file).split(sep).join("/"), readFileSync(file, "utf8")]);
}

export function docsPath(options) {
  if (options.checkout === null) return "node_modules/fuyu-plugin/docs";
  const docs = join(options.checkout, "docs", "plugins");
  const inside = !relative(options.checkout, options.dir).startsWith("..");
  return (inside ? relative(options.dir, docs) : docs).split(sep).join("/");
}

export function fillTemplate(text, options) {
  const quoted = (value) => JSON.stringify(value).slice(1, -1);
  const values = {
    name: options.name,
    css: options.css,
    displayNameEn: quoted(options.displayName.en),
    displayNameZh: quoted(options.displayName["zh-CN"]),
    docs: docsPath(options),
    services: options.checkout === null ? "fuyu-plugin/services" : "@fuyu/plugin-services",
    example: templateSpec(options.template).example,
  };
  return text.replace(/\{\{(\w+)\}\}/g, (match, key) => values[key] ?? match);
}

function rewriteStandaloneImports(text, standalone) {
  if (!standalone) return text;
  return text.replaceAll('"@fuyu/plugin-base/testing"', '"fuyu-plugin/testing"').replaceAll('"@fuyu/plugin-cli/eslint"', '"fuyu-plugin/eslint"').replaceAll('"@fuyu/plugin-base"', '"fuyu-plugin"').replaceAll('"@fuyu/plugin-cli"', '"fuyu-plugin"').replaceAll('"@fuyu/plugin-services"', '"fuyu-plugin/services"');
}

export function projectFiles(options) {
  const standalone = options.checkout === null;
  const templates = templateFiles().filter(([path]) => standalone || !path.startsWith(".github/"));
  const fill = (text) => rewriteStandaloneImports(fillTemplate(text, options), standalone);
  const files = new Map(templates.map(([path, text]) => [path, fill(text)]));
  const spec = templateSpec(options.template);
  for (const drop of spec.drop ?? []) files.delete(drop);
  if (spec.overlay) for (const [path, text] of templateFiles(spec.overlay)) files.set(path, fill(text));
  if (options.template === "desktop-widget") {
    files.set("src/island.tsx", desktopWidgetSource(options));
    files.set("src/styles.css", desktopWidgetStyles(options));
  }
  files.set("package.json", packageJson(options));
  files.set("README.md", readme(options));
  files.set("LICENSE", license(options));
  files.set(".gitignore", GITIGNORE);
  return new Map([...files].sort(([a], [b]) => a.localeCompare(b)));
}

export function scaffold(input) {
  const options = normalizeOptions(input);
  if (existsSync(options.dir) && readdirSync(options.dir).length > 0) throw new Error(`${options.dir} is not empty.`);
  const written = [];
  for (const [path, text] of projectFiles(options)) {
    const target = join(options.dir, path);
    mkdirSync(dirname(target), { recursive: true });
    writeFileSync(target, text);
    written.push(path);
  }
  return { options, written };
}
