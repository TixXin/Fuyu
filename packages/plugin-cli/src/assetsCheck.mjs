import { lstatSync, readFileSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import {
  MASCOT_PIXEL_FILE_EXTENSIONS,
  MASCOT_PIXEL_SHEET_EXTENSIONS,
  MASCOT_VECTOR_FILE_EXTENSIONS,
  MAX_MASCOT_MANIFEST_BYTES,
  MAX_MASCOT_SHEET_BYTES,
  MAX_MASCOT_VECTOR_BYTES,
  MAX_SOUND_FILE_BYTES,
  MAX_THEME_ASSET_BYTES,
  SOUND_EXTENSIONS,
  THEME_EXTENSIONS,
  isSafeRelativePath,
} from "@fuyu/plugin-manifest";

const UNSAFE_SVG = /<script\b|javascript:|on[a-z]+\s*=/i;

function isObject(value) {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

function inside(root, full) {
  const rel = relative(root, full);
  return Boolean(rel) && !rel.startsWith("..") && !rel.includes(":");
}

function checkFile(root, relPath, path, extensions, maxBytes, issues) {
  if (!isSafeRelativePath(relPath)) return null;
  const full = join(root, ...relPath.split("/"));
  if (!inside(root, full)) {
    issues.push({ path, code: "path", message: `${path} resolves outside the plugin folder` });
    return null;
  }
  const lower = relPath.toLowerCase();
  if (!extensions.some((ext) => lower.endsWith(ext))) {
    issues.push({ path, code: "path", message: `${path} must end with ${extensions.join(" or ")}` });
    return null;
  }
  let stat;
  try {
    stat = lstatSync(full);
  } catch {
    issues.push({ path, code: "missing", message: `${path} points to "${relPath}", which does not exist` });
    return null;
  }
  if (stat.isSymbolicLink()) {
    issues.push({ path, code: "symlink", message: `${path} points to a symbolic link "${relPath}"` });
    return null;
  }
  if (!stat.isFile()) {
    issues.push({ path, code: "special", message: `${path} must point to a regular file` });
    return null;
  }
  if (stat.size === 0 || stat.size > maxBytes) {
    issues.push({ path, code: "asset-size", message: `${path} ("${relPath}") must be between 1 byte and ${maxBytes} bytes` });
    return null;
  }
  return full;
}

export function checkAssets(dir, pkg, appKey = "fuyu") {
  const app = pkg?.[appKey];
  if (!isObject(app)) return [];
  const issues = [];

  if (Array.isArray(app.themes)) {
    app.themes.forEach((theme, index) => {
      if (!isObject(theme) || typeof theme.file !== "string") return;
      const at = `${appKey}.themes[${index}].file`;
      const full = checkFile(dir, theme.file, at, THEME_EXTENSIONS, MAX_THEME_ASSET_BYTES, issues);
      if (!full) return;
      try {
        const parsed = JSON.parse(readFileSync(full, "utf8").replace(/^\uFEFF/, ""));
        if (!isObject(parsed) || !isObject(parsed.appearance)) {
          issues.push({ path: at, code: "asset-content", message: `${at}: theme JSON must be an object with an "appearance" object` });
        }
      } catch (error) {
        issues.push({ path: at, code: "asset-content", message: `${at}: invalid JSON (${error instanceof Error ? error.message : String(error)})` });
      }
    });
  }

  if (Array.isArray(app.mascots)) {
    app.mascots.forEach((mascot, index) => {
      if (!isObject(mascot) || typeof mascot.file !== "string") return;
      const base = `${appKey}.mascots[${index}]`;
      if (mascot.kind === "pixel") {
        const manifestFull = checkFile(dir, mascot.file, `${base}.file`, MASCOT_PIXEL_FILE_EXTENSIONS, MAX_MASCOT_MANIFEST_BYTES, issues);
        let parsed = null;
        if (manifestFull) {
          try {
            parsed = JSON.parse(readFileSync(manifestFull, "utf8").replace(/^\uFEFF/, ""));
            if (!isObject(parsed)) {
              issues.push({ path: `${base}.file`, code: "asset-content", message: `${base}.file must be a JSON object` });
              parsed = null;
            }
          } catch (error) {
            issues.push({ path: `${base}.file`, code: "asset-content", message: `${base}.file: invalid JSON (${error instanceof Error ? error.message : String(error)})` });
          }
        }
        if (typeof mascot.sheet === "string") {
          checkFile(dir, mascot.sheet, `${base}.sheet`, MASCOT_PIXEL_SHEET_EXTENSIONS, MAX_MASCOT_SHEET_BYTES, issues);
        } else if (parsed && typeof parsed.spritesheetPath === "string" && isSafeRelativePath(mascot.file)) {
          const parent = dirname(mascot.file);
          const candidate = parent === "." ? parsed.spritesheetPath : `${parent}/${parsed.spritesheetPath}`;
          checkFile(dir, candidate, `${base}.file`, MASCOT_PIXEL_SHEET_EXTENSIONS, MAX_MASCOT_SHEET_BYTES, issues);
        }
      } else if (mascot.kind === "vector") {
        const svgFull = checkFile(dir, mascot.file, `${base}.file`, MASCOT_VECTOR_FILE_EXTENSIONS, MAX_MASCOT_VECTOR_BYTES, issues);
        if (svgFull) {
          const text = readFileSync(svgFull, "utf8");
          if (UNSAFE_SVG.test(text)) {
            issues.push({ path: `${base}.file`, code: "asset-content", message: `${base}.file: vector mascot SVG must not contain scripts or inline event handlers` });
          }
        }
      }
    });
  }

  if (Array.isArray(app.soundPacks)) {
    app.soundPacks.forEach((pack, index) => {
      if (!isObject(pack) || !isSafeRelativePath(pack.dir) || !isObject(pack.events)) return;
      const base = `${appKey}.soundPacks[${index}]`;
      for (const [eventName, file] of Object.entries(pack.events)) {
        if (typeof file !== "string" || !isSafeRelativePath(file)) continue;
        checkFile(dir, `${pack.dir}/${file}`, `${base}.events.${eventName}`, SOUND_EXTENSIONS, MAX_SOUND_FILE_BYTES, issues);
      }
    });
  }

  return issues;
}
