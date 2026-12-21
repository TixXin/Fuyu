import { writeFileSync } from "node:fs";

const BUILTIN_FILE_KEYS = new Set(["id", "disabled", "config", "disabledServices"]);

export function isPlainObject(value) {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

export function isLeftoverSwitch(entry) {
  return typeof entry.id === "string" && entry.name === undefined && entry.source === undefined && Object.keys(entry).every((key) => BUILTIN_FILE_KEYS.has(key));
}

export function sanitizeEntry(entry, builtinIds, file, warn, skipped) {
  if (!isPlainObject(entry)) {
    const reason = `skipped a non-object entry in ${file}`;
    skipped.push(reason);
    warn(reason);
    return null;
  }
  if (entry.id !== undefined && (typeof entry.id !== "string" || !entry.id.trim())) {
    const reason = `skipped an entry with invalid id ${JSON.stringify(entry.id)} in ${file}`;
    skipped.push(reason);
    warn(reason);
    return null;
  }
  if (entry.group === true) {
    if (!Array.isArray(entry.config)) {
      const reason = `skipped group entry ${entry.id ?? "(unnamed)"} with non-array config in ${file}`;
      skipped.push(reason);
      warn(reason);
      return null;
    }
    const children = [];
    for (const child of entry.config) {
      const clean = sanitizeEntry(child, builtinIds, file, warn, skipped);
      if (clean) children.push(clean);
    }
    return { ...entry, config: children };
  }
  const isBuiltin = typeof entry.id === "string" && builtinIds.has(entry.id);
  const hasName = typeof entry.name === "string" && entry.name.trim().length > 0;
  const hasSource = entry.source !== undefined;
  if (!isBuiltin && !hasSource && !hasName && !isLeftoverSwitch(entry)) {
    const reason = `skipped malformed entry ${entry.id ?? "(unnamed)"} in ${file}`;
    skipped.push(reason);
    warn(reason);
    return null;
  }
  let clean = entry;
  if (clean.trusted !== undefined && typeof clean.trusted !== "boolean") {
    warn(`entry ${clean.id ?? "(unnamed)"} in ${file} has non-boolean trusted; treating as untrusted`);
    clean = { ...clean, trusted: false };
  }
  if (clean.verified !== undefined && typeof clean.verified !== "boolean") {
    warn(`entry ${clean.id ?? "(unnamed)"} in ${file} has non-boolean verified; treating as unverified`);
    clean = { ...clean, verified: false };
  }
  if (clean.disabled !== undefined && typeof clean.disabled !== "boolean") {
    warn(`entry ${clean.id ?? "(unnamed)"} in ${file} has non-boolean disabled; ignoring disabled`);
    const { disabled: _disabled, ...rest } = clean;
    clean = rest;
  }
  return clean;
}

export function writeBackup(filename, content) {
  const stamp = new Date().toISOString().replace(/[:.]/g, "-");
  for (let attempt = 0; attempt < 100; attempt += 1) {
    const suffix = attempt === 0 ? "" : `-${attempt}`;
    const candidate = `${filename}.broken-${stamp}${suffix}`;
    try {
      writeFileSync(candidate, content, { encoding: "utf8", flag: "wx" });
      return candidate;
    } catch (error) {
      if (error?.code === "EEXIST") continue;
      return null;
    }
  }
  return null;
}
