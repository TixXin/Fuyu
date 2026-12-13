import * as esbuild from "esbuild";
import { existsSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join, resolve } from "node:path";
import {
  VIEW_PROTOCOL_VERSION,
  VIEW_SURFACES,
  adaptViewForSurface,
  createViewDocument,
  fromCommandView,
  fromMobileCard,
  fromTrayCard,
  isPlainObject,
  validateViewDocument,
} from "@fuyu/plugin-view";

import { fileURLToPath } from "node:url";

export const PREVIEW_SURFACES = VIEW_SURFACES;

const JSON_CANDIDATES = ["shots/views.json", "shots/view.json"];
const MODULE_CANDIDATES = ["shots/views.ts", "shots/views.mts", "shots/views.js", "shots/views.mjs"];
const VIEW_IMPORT = /^(?:@fuyu\/plugin-view|fuyu-plugin\/view)$/;
const VIEW_SUBPATH = /^(?:@fuyu\/plugin-view|fuyu-plugin\/view)\/([a-z-]+)$/;

function resolveViewModule(specifier) {
  const req = createRequire(import.meta.url);
  try {
    if (VIEW_IMPORT.test(specifier)) return req.resolve("@fuyu/plugin-view");
    const sub = VIEW_SUBPATH.exec(specifier);
    if (sub) return req.resolve(`@fuyu/plugin-view/${sub[1]}`);
  } catch {}
  if (VIEW_IMPORT.test(specifier)) {
    for (const rel of ["./view.mjs", "../view.mjs", "../dist/view.mjs"]) {
      const candidate = fileURLToPath(new URL(rel, import.meta.url));
      if (existsSync(candidate)) return candidate;
    }
  }
  return null;
}

async function loadModuleFile(dir, file) {
  const result = await esbuild.build({
    absWorkingDir: dir,
    entryPoints: [file],
    bundle: true,
    format: "esm",
    platform: "node",
    target: "node22.15",
    write: false,
    logLevel: "silent",
    plugins: [
      {
        name: "fuyu-preview-view-resolve",
        setup(build) {
          build.onResolve({ filter: /^(?:@fuyu\/plugin-view|fuyu-plugin\/view)(?:\/[a-z-]+)?$/ }, (args) => {
            const target = resolveViewModule(args.path);
            return target ? { path: target } : undefined;
          });
        },
      },
    ],
  });
  const code = result.outputFiles[0]?.text ?? "";
  const url = `data:text/javascript;base64,${Buffer.from(code, "utf8").toString("base64")}`;
  const mod = await import(url);
  const raw = mod.views ?? mod.view ?? mod.default;
  return typeof raw === "function" ? await raw() : raw;
}

function coerceDocument(raw, idFallback) {
  if (!isPlainObject(raw)) return null;
  if (raw.protocol === VIEW_PROTOCOL_VERSION && isPlainObject(raw.block)) {
    return raw.id ? raw : { ...raw, id: idFallback };
  }
  if (typeof raw.type === "string") {
    if (["list", "grid", "detail", "form"].includes(raw.type) && (raw.navigationTitle !== undefined || raw.submit !== undefined)) {
      return fromCommandView(raw, { id: idFallback });
    }
    return createViewDocument(raw, { id: idFallback });
  }
  if (typeof raw.kind === "string" && ["status", "list", "controls"].includes(raw.kind)) {
    const usesCommand =
      (raw.kind === "controls" && Array.isArray(raw.controls) && raw.controls.some((c) => isPlainObject(c) && typeof c.command === "string")) ||
      (raw.kind === "list" && Array.isArray(raw.items) && raw.items.some((i) => isPlainObject(i?.action) && typeof i.action.command === "string"));
    return usesCommand ? fromTrayCard(raw, { id: idFallback }) : fromMobileCard(raw, { id: idFallback });
  }
  return null;
}

function normalizeEntries(raw, source) {
  if (!raw) return [];
  if (Array.isArray(raw)) {
    return raw.map((item, index) => ({
      id: isPlainObject(item) && typeof item.id === "string" && item.id ? item.id : `view-${index + 1}`,
      doc: coerceDocument(item, `view-${index + 1}`),
      source,
    }));
  }
  if (isPlainObject(raw)) {
    if (raw.protocol === VIEW_PROTOCOL_VERSION || typeof raw.type === "string" || typeof raw.kind === "string") {
      const id = typeof raw.id === "string" && raw.id ? raw.id : "default";
      return [{ id, doc: coerceDocument(raw, id), source }];
    }
    if (Array.isArray(raw.views)) return normalizeEntries(raw.views, source);
    if (isPlainObject(raw.views)) return normalizeEntries(raw.views, source);
    if (raw.view !== undefined) return normalizeEntries(raw.view, source);
    return Object.entries(raw).map(([key, value]) => ({
      id: key,
      doc: coerceDocument(value, key),
      source,
    }));
  }
  return [];
}

async function discoverRawViews(root, pkg, appKey) {
  const warnings = [];
  for (const rel of JSON_CANDIDATES) {
    const file = join(root, rel);
    if (!existsSync(file)) continue;
    try {
      return { raw: JSON.parse(readFileSync(file, "utf8")), source: rel, warnings };
    } catch (error) {
      warnings.push({ path: rel, code: "preview:view", message: `could not parse ${rel}: ${error instanceof Error ? error.message : String(error)}` });
      return { raw: null, source: rel, warnings };
    }
  }
  for (const rel of MODULE_CANDIDATES) {
    const file = join(root, rel);
    if (!existsSync(file)) continue;
    try {
      return { raw: await loadModuleFile(root, file), source: rel, warnings };
    } catch (error) {
      warnings.push({ path: rel, code: "preview:view", message: `could not load ${rel}: ${error instanceof Error ? error.message : String(error)}` });
      return { raw: null, source: rel, warnings };
    }
  }
  const sampleJson = join(root, "shots", "sample.json");
  if (existsSync(sampleJson)) {
    try {
      const parsed = JSON.parse(readFileSync(sampleJson, "utf8"));
      if (parsed && (parsed.views !== undefined || parsed.view !== undefined)) {
        return { raw: parsed.views ?? parsed.view, source: "shots/sample.json", warnings };
      }
    } catch {}
  }
  const app = pkg?.[appKey];
  if (isPlainObject(app) && app.previewViews !== undefined) {
    if (typeof app.previewViews === "string") {
      const target = resolve(root, app.previewViews);
      if (existsSync(target)) {
        try {
          return { raw: JSON.parse(readFileSync(target, "utf8")), source: app.previewViews, warnings };
        } catch (error) {
          warnings.push({ path: `${appKey}.previewViews`, code: "preview:view", message: `could not parse ${app.previewViews}: ${error instanceof Error ? error.message : String(error)}` });
        }
      } else {
        warnings.push({ path: `${appKey}.previewViews`, code: "preview:view", message: `previewViews file not found: ${app.previewViews}` });
      }
    } else {
      return { raw: app.previewViews, source: `package.json#${appKey}.previewViews`, warnings };
    }
  }
  return { raw: null, source: null, warnings };
}

export async function loadPreviewViews(root, pkg, options = {}) {
  const appKey = options.appKey ?? "fuyu";
  const locale = options.locale ?? "zh-CN";
  const { raw, source, warnings } = await discoverRawViews(root, pkg, appKey);
  if (!raw) return { views: [], warnings };
  const entries = normalizeEntries(raw, source);
  const views = [];
  for (const entry of entries) {
    if (!entry.doc) {
      warnings.push({ path: entry.source ?? "views", code: "preview:view", message: `skipped invalid view "${entry.id}"` });
      continue;
    }
    const validation = validateViewDocument(entry.doc);
    for (const err of validation.errors) {
      warnings.push({ path: `${entry.id}.${err.path}`, code: `view:${err.code}`, message: err.message });
    }
    const surfaces = Object.fromEntries(
      PREVIEW_SURFACES.map((surfaceId) => [surfaceId, adaptViewForSurface(entry.doc, surfaceId, { locale })]),
    );
    views.push({ id: entry.id, source: entry.source, doc: entry.doc, validation, surfaces });
  }
  return { views, warnings };
}
