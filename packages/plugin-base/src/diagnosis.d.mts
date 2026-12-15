import type { LocaleId } from "./protocol.mjs";

export type DiagnosisLevel = "error" | "warning" | "info";

export type DiagnosisCode =
  | "turned-off"
  | "dormant"
  | "safe-mode"
  | "bisect-off"
  | "optional-service-missing"
  | "package-missing"
  | "engine-mismatch"
  | "dev-engine-mismatch"
  | "manifest-invalid"
  | "load-rejected"
  | "required-plugin-missing"
  | "required-plugin-off"
  | "required-plugin-version"
  | "service-missing"
  | "app-service-missing"
  | "service-provider-off"
  | "service-provider-failed"
  | "service-provider-waiting"
  | "service-provider-not-running"
  | "service-not-provided"
  | "import-failed"
  | "start-failed"
  | "config-invalid"
  | "config-ignored"
  | "service-conflict"
  | "service-name-not-allowed"
  | "experimental-undeclared"
  | "permission-restricted"
  | "permission-denied"
  | "restricted-host-failed"
  | "service-restricted"
  | "service-out-of-reach"
  | "seam-out-of-reach"
  | "network-undeclared"
  | "manifest-undeclared"
  | "paused-errors"
  | "paused-hang"
  | "paused-oom";

export interface DiagnosisProblem {
  code: DiagnosisCode;
  level: DiagnosisLevel;
  service?: string;
  provider?: string;
  plugin?: string;
  range?: string;
  found?: string;
  current?: string;
  reason?: string;
  error?: string;
  detail?: string;
  state?: string;
  scope?: string;
  mode?: string;
  capability?: string;
  errors?: number | string[];
  seconds?: number;
  quotaMb?: number;
  hosts?: string[];
  keys?: string[];
  names?: string[];
  conditions?: string[];
}

export interface DiagnosisUse {
  service?: string;
  plugin?: string;
  required?: boolean;
  range?: string;
  provider?: string | null;
  ready: boolean;
}

export interface DiagnosisUser {
  plugin: string;
  service?: string;
  required?: boolean;
  range?: string;
}

export interface PluginDiagnosis {
  id: string;
  state: string;
  kind?: string;
  source?: string;
  version?: string;
  displayName?: Record<string, string>;
  problems: DiagnosisProblem[];
  uses: DiagnosisUse[];
  usedBy: DiagnosisUser[];
}

export interface DiagnosisText {
  message: string;
  fix: string;
}

export declare const DIAGNOSIS_LEVELS: readonly DiagnosisLevel[];
export declare const DIAGNOSIS: Readonly<Record<DiagnosisCode, Readonly<{ level: DiagnosisLevel; en: DiagnosisText; "zh-CN": DiagnosisText }>>>;
export declare const DIAGNOSIS_NOTES: Readonly<Record<"market-has" | "market-none", Readonly<Record<LocaleId, string>>>>;
export function fillDiagnosis(template: string, params?: object): string;
export function explainProblem(problem: { code: string } & object, locale?: LocaleId): { code: string; level: DiagnosisLevel; message: string; fix: string };
export function diagnosisNote(note: "market-has" | "market-none", params?: object, locale?: LocaleId): string;
