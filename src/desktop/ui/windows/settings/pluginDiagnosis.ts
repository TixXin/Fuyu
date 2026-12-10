import { DIAGNOSIS, fillDiagnosis, type DiagnosisLevel, type DiagnosisProblem, type DiagnosisUse, type DiagnosisUser, type PluginDiagnosis } from "@fuyu/plugin-base/diagnosis";
import type { MarketCatalogSnapshot } from "@fuyu/plugin-services";
import type { SettingsPluginDiagnosisText } from "../../i18n/sections/settings/pluginDiagnosis";

export type { DiagnosisProblem, DiagnosisUse, DiagnosisUser, PluginDiagnosis };

export type DiagnosisReader = (plugin: string) => Promise<PluginDiagnosis | null>;

export const HOST_PROVIDER = "host";
const MARKET_CODES = new Set(["service-missing", "app-service-missing"]);

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);
const text = (value: unknown): string | undefined => (typeof value === "string" ? value : undefined);

function problemOf(value: unknown): DiagnosisProblem | null {
  if (!isRecord(value) || typeof value.code !== "string" || !Object.prototype.hasOwnProperty.call(DIAGNOSIS, value.code)) return null;
  const code = value.code as keyof typeof DIAGNOSIS;
  return { ...value, code, level: DIAGNOSIS[code].level } as DiagnosisProblem;
}

function useOf(value: unknown): DiagnosisUse | null {
  if (!isRecord(value) || (typeof value.service !== "string" && typeof value.plugin !== "string")) return null;
  return { service: text(value.service), plugin: text(value.plugin), required: value.required !== false, range: text(value.range), provider: text(value.provider) ?? null, ready: value.ready === true };
}

function userOf(value: unknown): DiagnosisUser | null {
  if (!isRecord(value) || typeof value.plugin !== "string") return null;
  return { plugin: value.plugin, service: text(value.service), required: value.required !== false, range: text(value.range) };
}

const listOf = <T>(value: unknown, pick: (item: unknown) => T | null): T[] => (Array.isArray(value) ? value.map(pick).filter((item): item is T => item !== null) : []);

export function normalizeDiagnosis(value: unknown): PluginDiagnosis | null {
  if (!isRecord(value) || typeof value.id !== "string" || typeof value.state !== "string") return null;
  return { id: value.id, state: value.state, problems: listOf(value.problems, problemOf), uses: listOf(value.uses, useOf), usedBy: listOf(value.usedBy, userOf) };
}

export function problemText(texts: SettingsPluginDiagnosisText, problem: DiagnosisProblem): { message: string; fix: string } {
  const entry = texts.codes[problem.code];
  return { message: fillDiagnosis(entry.message, problem), fix: fillDiagnosis(entry.fix, problem) };
}

export function levelOrder(level: DiagnosisLevel): number {
  return level === "error" ? 0 : level === "warning" ? 1 : 2;
}

export function marketProvidersOf(snapshot: MarketCatalogSnapshot | null | undefined, problem: DiagnosisProblem): string[] | null {
  if (!MARKET_CODES.has(problem.code) || !problem.service) return null;
  if (!snapshot) return null;
  const service = problem.service;
  return snapshot.plugins
    .filter((plugin) => [plugin.install, plugin.manual, plugin.autoUpdate].some((candidate) => candidate?.confirmation.provides.includes(service)))
    .map((plugin) => plugin.name);
}

export function namedPlugins(problem: DiagnosisProblem): string[] {
  return [problem.provider, problem.plugin].filter((id): id is string => typeof id === "string" && id !== HOST_PROVIDER && id !== "?");
}
