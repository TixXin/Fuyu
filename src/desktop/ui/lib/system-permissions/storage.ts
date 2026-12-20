import { readJson, removeItem, writeJson } from "../storage.ts";
import type { SystemPermissionKind } from "./api";

export const PERMISSION_RECHECK_KEY = "fuyu-permission-recheck";

const KNOWN_KINDS: readonly SystemPermissionKind[] = ["accessibility", "screenRecording"];

function isPermissionKind(value: unknown): value is SystemPermissionKind {
  return typeof value === "string" && (KNOWN_KINDS as readonly string[]).includes(value);
}

export function normalizePermissionRechecks(raw: unknown): SystemPermissionKind[] {
  if (!Array.isArray(raw)) return [];
  const unique = new Set<SystemPermissionKind>();
  for (const item of raw) {
    if (isPermissionKind(item)) unique.add(item);
  }
  return [...unique];
}

export function loadPermissionRechecks(): ReadonlySet<SystemPermissionKind> {
  return new Set(normalizePermissionRechecks(readJson(PERMISSION_RECHECK_KEY)));
}

function savePermissionRechecks(kinds: ReadonlySet<SystemPermissionKind>): ReadonlySet<SystemPermissionKind> {
  const list = [...kinds];
  if (list.length === 0) removeItem(PERMISSION_RECHECK_KEY);
  else writeJson(PERMISSION_RECHECK_KEY, list);
  return new Set(list);
}

export function markPermissionRecheck(kind: SystemPermissionKind): ReadonlySet<SystemPermissionKind> {
  const next = new Set(loadPermissionRechecks());
  next.add(kind);
  return savePermissionRechecks(next);
}

export function clearPermissionRecheck(kind: SystemPermissionKind): ReadonlySet<SystemPermissionKind> {
  const next = new Set(loadPermissionRechecks());
  if (!next.delete(kind)) return next;
  return savePermissionRechecks(next);
}
