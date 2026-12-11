import { readJson, writeJson } from "../../../lib/storage.ts";

export const SHELL_INTEGRATION_KEY = "fuyu-shell-integration";

export type ShellIntegrationPreference = { enabled: boolean };

export function normalizeShellIntegration(stored: unknown): ShellIntegrationPreference {
  if (typeof stored !== "object" || stored === null) return { enabled: false };
  return { enabled: (stored as Record<string, unknown>).enabled === true };
}

export function loadShellIntegration(): ShellIntegrationPreference {
  return normalizeShellIntegration(readJson(SHELL_INTEGRATION_KEY));
}

export function saveShellIntegration(preference: ShellIntegrationPreference) {
  writeJson(SHELL_INTEGRATION_KEY, preference);
}
