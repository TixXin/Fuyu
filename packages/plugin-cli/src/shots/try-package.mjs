import { mkdirSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { readManifest } from "../build.mjs";
import { sourceFor } from "../entries.mjs";
import { BuildError } from "../errors.mjs";
import { bundleShots, findSample } from "./bundle.mjs";
import { SHELL_CSS } from "./harness.mjs";
import { TRY_CSS } from "./try.mjs";

export const TRY_PACKAGE_FILES = Object.freeze({ page: "index.html", script: "try.js", style: "try.css" });

export const TRY_PACKAGE_CSP = [
  "default-src 'none'",
  "script-src 'self'",
  "style-src 'self'",
  "img-src 'self' data:",
  "font-src data:",
  "media-src data:",
  "connect-src 'none'",
  "base-uri 'none'",
  "form-action 'none'",
].join("; ");

const escapeText = (text) => String(text).replace(/[<>&"]/g, (char) => `&#${char.charCodeAt(0)};`);

export function tryPackageFiles({ js, css, title = "" }) {
  const page = [
    '<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">',
    `<title>${escapeText(title)}</title>`,
    `<link rel="stylesheet" href="./${TRY_PACKAGE_FILES.style}">`,
    '</head><body><div id="stage" class="stage"></div><p id="error" class="fuyu-try__error" role="alert" hidden></p><div id="toast" class="fuyu-try__toast" role="status" hidden></div>',
    `<script src="./${TRY_PACKAGE_FILES.script}"></script>`,
    "</body></html>\n",
  ].join("");
  return { [TRY_PACKAGE_FILES.page]: page, [TRY_PACKAGE_FILES.script]: js, [TRY_PACKAGE_FILES.style]: `${SHELL_CSS}\n${TRY_CSS}\n${css}` };
}

export async function tryPackage(dir, options = {}) {
  const root = resolve(dir);
  const appKey = options.appKey ?? "fuyu";
  const pkg = readManifest(root);
  const app = pkg?.[appKey];
  if (typeof app?.client?.island !== "string") throw new BuildError(`a try package runs the island part, and this plugin has none (${appKey}.client.island)`);
  const sample = findSample(root);
  if (!sample) throw new BuildError("a try package needs sample data in shots/sample.ts: without it every host call fails");
  const client = join(root, sourceFor(root, app.client.island, `${appKey}.client.island`));
  const bundled = await bundleShots({ dir: root, client, sample, mode: "try" });
  const outDir = resolve(root, options.outDir ?? "build/try");
  mkdirSync(outDir, { recursive: true });
  const files = tryPackageFiles({ ...bundled, title: String(pkg.name ?? "") });
  for (const [name, text] of Object.entries(files)) writeFileSync(join(outDir, name), text);
  return { dir: root, outDir, files: Object.keys(files), sample, warnings: bundled.warnings, csp: TRY_PACKAGE_CSP };
}
