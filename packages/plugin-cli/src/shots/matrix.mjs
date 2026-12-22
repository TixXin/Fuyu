import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { readManifest } from "../build.mjs";
import { BuildError, UsageError } from "../errors.mjs";
import { appStyles } from "../preview.mjs";
import { boardEntries } from "../preview/island.mjs";
import { createScratch } from "../sources.mjs";
import { withBrowser } from "./browser.mjs";
import { bundleShots, findSample } from "./bundle.mjs";
import { tryPage } from "./try.mjs";

export const DEFAULT_MATRIX_DIR = "build/shots-matrix";
export const MATRIX_THEMES = Object.freeze(["dark", "light"]);
export const MATRIX_LOCALES = Object.freeze(["zh-CN", "en"]);
export const MATRIX_SIZES = Object.freeze(["wide", "narrow"]);
const STATE = "window.__fuyuShots ? JSON.stringify(window.__fuyuShots) : null";

function only(value, all, flag) {
  if (value === undefined) return all;
  if (!all.includes(value)) throw new UsageError(`${flag} is ${all.join(" or ")}`);
  return [value];
}

export function planMatrix(options = {}) {
  const themes = only(options.theme, MATRIX_THEMES, "--theme");
  const locales = only(options.locale, MATRIX_LOCALES, "--locale");
  const sizes = only(options.size, MATRIX_SIZES, "--size");
  return themes.flatMap((theme) => locales.flatMap((locale) => sizes.map((size) => ({ theme, locale, size, file: `${theme}-${locale}-${size}.png` }))));
}

export async function shotsMatrix(dir, options = {}) {
  const root = resolve(dir);
  const appKey = options.appKey ?? "fuyu";
  const pkg = readManifest(root);
  const app = pkg?.[appKey];
  if (!app || typeof app !== "object") throw new BuildError(`package.json has no ${appKey} section`);
  const plan = planMatrix(options);
  const scale = options.scale ?? 2;
  if (![1, 2, 3].includes(scale)) throw new UsageError("--scale is 1, 2 or 3");
  const entries = boardEntries(root, app, appKey);
  if (!entries.client && !entries.settings && !entries.pluginWindow) throw new BuildError(`the matrix captures the island part, the settings sections and the plugin windows, and this plugin has none of them (${appKey}.client.island, ${appKey}.client.settings, ${appKey}.client["plugin-window"])`);
  const sample = options.sample ? resolve(root, options.sample) : findSample(root);
  if (options.sample && !existsSync(sample)) throw new BuildError(`no sample file at ${sample}`);
  const outDir = resolve(root, options.outDir ?? DEFAULT_MATRIX_DIR);
  const bundled = await bundleShots({ dir: root, ...entries, sample, plugin: String(pkg.name ?? ""), mode: "matrix" });
  const warnings = [...bundled.warnings];
  const scratch = createScratch("fuyu-plugin-matrix-");
  try {
    mkdirSync(scratch.root, { recursive: true });
    const pageFile = join(scratch.root, "matrix.html");
    writeFileSync(pageFile, tryPage({ js: bundled.js, css: bundled.css, plugin: String(pkg.name ?? ""), appCss: await appStyles(), frozen: true }));
    const url = pathToFileURL(pageFile).href;
    const files = [];
    const unanswered = new Set();
    await withBrowser(
      async (page) => {
        mkdirSync(outDir, { recursive: true });
        for (const [index, cell] of plan.entries()) {
          await page.open(`${url}?cell=${index}#${new URLSearchParams({ theme: cell.theme, locale: cell.locale, size: cell.size })}`);
          const state = JSON.parse(await page.until(STATE, cell.file));
          if (state.state === "failed") throw new BuildError(`${cell.file}: ${state.error}`);
          for (const missing of [...state.unanswered, ...state.unansweredServices]) unanswered.add(missing);
          if (!state.settled) warnings.push({ code: "shots:unsettled", file: cell.file, message: "the page was still changing after 8 seconds; the screenshot shows it as it was then" });
          const clip = { x: Math.floor(state.rect.x), y: Math.floor(state.rect.y), width: Math.ceil(state.rect.width), height: Math.ceil(state.rect.height) };
          const file = join(outDir, cell.file);
          writeFileSync(file, await page.capture(clip));
          files.push({ file, theme: cell.theme, locale: cell.locale, size: cell.size, slots: state.slots, width: clip.width * scale, height: clip.height * scale });
        }
      },
      { env: options.env, scale },
    );
    for (const method of [...unanswered].sort()) {
      warnings.push({ code: "shots:unanswered", message: `the sample has no answer for "${method}"; add it to ${method.includes(" ") ? "services" : "host.calls"} in ${sample ? "the sample" : "shots/sample.ts"}` });
    }
    return { dir: root, outDir, sample, files, warnings };
  } finally {
    scratch.dispose();
  }
}

export async function matrixCommand(values, positionals, io, out) {
  if (values.color !== undefined || values["no-cover"]) throw new UsageError("--matrix makes no cover: leave out --color and --no-cover");
  const result = await shotsMatrix(resolve(io.cwd, positionals[0] ?? "."), {
    outDir: values.out ? resolve(io.cwd, values.out) : undefined,
    sample: values.sample ? resolve(io.cwd, values.sample) : undefined,
    theme: values.theme,
    locale: values.locale,
    scale: values.scale === undefined ? undefined : Number(values.scale),
    env: io.env,
  });
  result.warnings.forEach(out.warn);
  for (const cell of result.files) out.out(`wrote ${out.show(cell.file)} (${cell.width}x${cell.height}, ${cell.theme}, ${cell.locale}, ${cell.size})`);
  if (!result.sample) out.out("no shots/sample.ts: the plugin was captured without data");
  return 0;
}
