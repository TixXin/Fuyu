import type { PluginManifest, PrivateKeyInput, SigningKeyObject } from "@fuyu/plugin-manifest";
import type { Localized, RevocationState, SignatureObject } from "@fuyu/plugin-market";
import type { DryRunResult, Finding, Report } from "@fuyu/plugin-review";
import type { DiagnosisProblem, PluginDiagnosis } from "@fuyu/plugin-base/diagnosis";

export interface Issue {
  code?: string;
  message: string;
  path?: string;
  file?: string;
  line?: number;
  column?: number;
  domain?: string;
  /** How to fix it, in English; `check` adds it to every issue whose code is documented. */
  fix?: string;
  /** The section about the code on the errors page of the plugin docs. */
  docs?: string;
}

export declare class BuildError extends Error {
  issues: Issue[];
  constructor(message: string, issues?: Issue[]);
}

export interface BuildSettings {
  shared?: Readonly<Record<string, string>>;
  hostExternal?: readonly string[];
  appModules?: readonly string[];
  packageDepth?: number | boolean | null;
  nodeTarget?: string;
  browserTarget?: string;
}

export interface BuildOptions extends BuildSettings {
  appKey?: string;
  official?: boolean;
  allowExperimental?: boolean;
  outDir?: string;
}

export interface BuildResult {
  dir: string;
  outDir: string;
  manifest: PluginManifest;
  nodeApis: string[];
  files: string[];
  /** Modules the app shares with plugin windows (`react`, `fuyu-plugin/ui`, ...) that the window code imports. */
  sharedModules: string[];
  warnings: Issue[];
}

export interface PackOptions extends BuildOptions {
  file?: string;
  packDir?: string;
  signingKey?: PrivateKeyInput;
}

export interface PackResult extends BuildResult {
  file: string;
  digest: string;
  size: number;
  sha256: string;
  signedBy: string | null;
}

export interface CheckResult {
  ok: boolean;
  errors: Issue[];
  warnings: Issue[];
  findings: Finding[];
  manifest: PluginManifest | null;
}

export interface EntryPlan {
  host: { output: string; source: string } | null;
  clients: { window: string; output: string; source: string }[];
  config: { output: string; source: string } | null;
}

export interface CommitFields {
  name: string;
  version: string;
  repository: string;
  commit: string;
}

export interface SourceInfo {
  kind: "directory" | "commit";
  spec: string;
  commit?: string;
  skipped?: string[];
}

export interface Writable {
  write(chunk: string): unknown;
}

export declare const VERSION: string;
export declare const DEFAULT_OUT_DIR: string;
export declare const DEFAULT_PACK_DIR: string;
export declare const BUILD_ONLY_FIELDS: readonly string[];
export declare const OUTPUT_DIR: "dist";
export declare const SOURCE_DIR: "src";
export declare const SOURCE_EXTENSIONS: readonly string[];
export declare const DEFAULT_FILES: readonly string[];
export declare const DEFAULT_SHARED_MODULES: Readonly<Record<string, string>>;
export declare const HOST_EXTERNALS: readonly string[];
export declare const APP_MODULES: readonly string[];
export declare const INSTALLED_PACKAGE_DEPTH: 3;
export declare const KEY_ENV: "FUYU_PLUGIN_SIGNING_KEY";

export declare function build(dir: string, options?: BuildOptions): Promise<BuildResult>;
export declare function pack(dir: string, options?: PackOptions): Promise<PackResult>;
export interface CheckOptions extends BuildOptions {
  /**
   * What to do with the listing checks (screenshots, description, names): leave them out, report them
   * as warnings, or as errors. Defaults to "off"; the `check` command uses "warn", and "error" with `--strict`.
   */
  listing?: "off" | "warn" | "error";
}

export declare function check(dir: string, options?: CheckOptions): Promise<CheckResult>;
/** The fix for every documented issue code, in English. The docs site's errors page has a section per code. */
export declare const ISSUE_CODES: Readonly<Record<string, string>>;
/** The issue with `fix` and `docs` added when its code is documented; otherwise the issue unchanged. */
export declare function explainIssue<T extends Issue>(issue: T): T;
/** The link to the code's section on the errors page of the plugin docs site. */
export declare function issueDocsUrl(code: string): string;
export declare const AGENT_RULES_BEGIN: "<!-- BEGIN:fuyu-plugin-agent-rules -->";
export declare const AGENT_RULES_END: "<!-- END:fuyu-plugin-agent-rules -->";
/** Put this anywhere in AGENTS.md and `dev` and `check` leave the file alone. */
export declare const AGENT_RULES_OFF: "<!-- fuyu-plugin-agent-rules: off -->";
/** The block `dev` and `check` keep in AGENTS.md, markers included, pointing at `docs` (default node_modules/fuyu-plugin/docs). */
export declare function agentRules(options?: { docs?: string }): string;
/** Where the project's AGENTS.md block points: the docs of the fuyu-plugin it installs, or of the Fuyu checkout it links. */
export declare function agentDocsPath(dir: string): string;
/**
 * Brings the block in the project's AGENTS.md up to date and leaves the rest of the file as it is: appends the block
 * to a file without one, and does nothing when there is no AGENTS.md, when it holds AGENT_RULES_OFF, or when its
 * markers are broken ("damaged").
 */
export declare function syncAgentRules(dir: string): { file: string; status: "missing" | "off" | "added" | "current" | "updated" | "damaged" };
export * from "./preview.mjs";
export * from "./publish.mjs";
export interface IconOptions {
  /** A lucide icon name (or one of its older names), or the path of an .svg file with your own line drawing. */
  glyph: string;
  /** The plugin's colour as #rrggbb or #rgb. */
  color: string;
  /** Where to write; defaults to the manifest's `fuyu.icon`, else `assets/icon.svg`. */
  out?: string;
  appKey?: string;
}

export interface IconResult {
  file: string;
  glyph: string;
  color: string;
  replaced: boolean;
  /** Hints about the colour: too light, too dark, grey, or close to an official plugin's. */
  notes: Issue[];
}

export declare const DEFAULT_ICON_FILE: "assets/icon.svg";
/** The colour and lucide glyph of each official plugin; `glyph` is null where the icon is drawn by hand. */
export declare const OFFICIAL_ICONS: Readonly<Record<string, { color: string; glyph: string | null }>>;
/** Write the plugin icon: a rounded tile tinted with the colour, and the glyph as a line drawing in that colour. */
export declare function icon(dir: string, options: IconOptions): Promise<IconResult>;
/** The icon file's text for a glyph body (the SVG shapes) and a colour. */
export declare function renderIcon(input: { body: string; color: string }): string;
export declare function findGlyph(name: string): Promise<{ name: string; body: string } | null>;
export declare function searchGlyphs(word: string, limit?: number): Promise<string[]>;
export declare function glyphFromSvg(text: string): { body: string | null; problem: string | null };
export declare function normalizeColor(value: unknown): string | null;
/** Distance between two colours in OKLab; under 0.05 they read as the same colour on a plugin list. */
export declare function toneDistance(a: string, b: string): number;
export declare function assessTone(color: string, options?: { except?: string | null; taken?: Record<string, { color: string }> }): Issue[];
export * from "./shots.mjs";
/** The listing checks on their own: what a user would notice on the market card and the plugin page. */
export declare function lintListing(dir: string, manifest: Record<string, unknown> | null, options?: { appKey?: string }): Issue[];
export declare function resolveBuildOptions(options?: BuildOptions): Required<Omit<BuildOptions, "outDir">>;
export declare function readManifest(dir: string): Record<string, unknown>;
export declare function builtManifest(pkg: Record<string, unknown>, appKey: string, nodeApis: string[], builtWith?: string): PluginManifest;
export declare function builtinName(specifier: string): string | null;
export declare function planEntries(dir: string, app: Record<string, unknown>, appKey?: string): EntryPlan;
export declare function sourceFor(dir: string, output: string, field: string): string;
export declare function selectFiles(dir: string, app: Record<string, unknown>, files: readonly string[] | undefined, options?: { exclude?: string[]; warn?: (issue: Issue) => void }): string[];
export declare function compareDeclarations(input: {
  app: Record<string, any>;
  appKey?: string;
  host: { file: string; text: string } | null;
  clients: { file: string; text: string }[];
  nodeApis: string[];
  sourceNodeApis?: unknown;
}): Issue[];
export declare function sharedPath(output: string, target: string, packageDepth?: number | null): string;

export declare function reviewSources(input: {
  oldSpec: string;
  newSpec: string;
  repo?: string;
  path?: string;
  oldBuilt?: string | null;
  newBuilt?: string | null;
  /** What `plugin-review`'s dry run saw for each version; the report then lists what the new one touches first. */
  oldDryRun?: DryRunResult | null;
  newDryRun?: DryRunResult | null;
}): { report: Report; markdown: string; sources: { old: SourceInfo | null; new: SourceInfo } };

export declare function defaultKeyFile(home?: string): string;
export declare function loadSigningKey(options?: { file?: string; env?: Record<string, string | undefined>; platform?: string; home?: string }): { privateKey: SigningKeyObject; source: string };
export declare function generateSigningKey(options?: { file?: string; platform?: string; home?: string }): { keyId: string; publicKey: string; file: string };
export declare function githubUrl(repository: unknown): string | null;
export declare function commitFields(dir: string, options?: { commit?: string; repository?: string }): CommitFields;
export declare function signCommitAt(
  dir: string,
  privateKey: PrivateKeyInput,
  options?: { commit?: string; repository?: string },
): CommitFields & { authorSignature: SignatureObject; publicKey: string };
export declare function signPackageFile(file: string, privateKey: PrivateKeyInput, out?: string): { file: string; name: string; version: string; digest: string; keyId: string };

export declare function run(argv: string[], io?: { stdout?: Writable; stderr?: Writable; cwd?: string; env?: Record<string, string | undefined> }): Promise<number>;

export interface DevOptions extends BuildOptions {
  dataDir?: string;
  configFile?: string;
  once?: boolean;
  cleanOnly?: boolean;
  debounceMs?: number;
  slowMs?: number | null;
  onRebuild?: (result: BuildResult) => void;
  onError?: (error: unknown) => void;
}

export interface DevSession {
  id: string;
  ymlFile: string;
  cleaned: boolean;
  result: BuildResult | null;
  rebuild?: () => Promise<BuildResult>;
  close: (options?: { clean?: boolean }) => Promise<void>;
}

export declare const DEV_DIR_ENV: "FUYU_PLUGINS_V3_DIR";
export declare function defaultDataDir(home?: string): string;
export declare function registerDevEntry(ymlFile: string, id: string, devOutDir: string, options?: { disabled?: boolean; slowMs?: number | null }): string;
export declare function unregisterDevEntry(ymlFile: string, id: string): boolean;
export declare function dev(dir: string, options?: DevOptions): Promise<DevSession>;

export type DevLogRecord =
  | { at: number; kind: "log"; level: "error" | "warn" | "info" | "debug"; source: "console" | "logger"; name?: string; window?: string; text: string }
  | { at: number; kind: "error"; level: "error"; source?: "error" | "rejection" | "load"; window?: string; text: string }
  | { at: number; kind: "status"; level: "error" | "info"; state: string; error?: string; reason?: string; waitingFor?: string[] }
  | { at: number; kind: "reload"; level: "info" }
  | { at: number; kind: "diagnosis"; level: "error" | "warn"; problems: DiagnosisProblem[] }
  | { at: number; kind: "call"; level: "debug" | "warn"; service: string; method: string; ms: number; ok: boolean; params?: string; code?: string; error?: string; from?: string; skipped?: number }
  | { at: number; kind: "perf"; type: "startup"; level: "info"; ms: number; importMs: number; waitMs: number; applyMs: number; text: string }
  | { at: number; kind: "perf"; type: "slow"; level: "warn"; label: string; ms: number; thresholdMs: number; where?: string; text: string }
  | { at: number; kind: "perf"; type: "lag"; level: "warn"; ms: number; suspects: { plugin: string; label: string; ms: number }[]; text: string };

export declare const DEV_LOG_DIR: "dev-logs";
export declare const DEV_LOG_HOST: "host.json";
export declare const INSPECTOR_PORT: 9229;
export declare function devLogFile(dataDir: string, id: string): string;
export declare function hostInfoFile(dataDir: string): string;
export declare function readDevLog(file: string, options?: { lines?: number }): DevLogRecord[];
export declare function followDevLog(
  file: string,
  onRecord: (record: DevLogRecord) => void,
  options?: { pollMs?: number; fromStart?: boolean; keepAlive?: boolean },
): { tick: () => void; close: () => void };
export declare function formatRecord(record: DevLogRecord, options?: { color?: boolean }): string;
export type ExplainedDiagnosis = Omit<PluginDiagnosis, "problems"> & { problems: (DiagnosisProblem & { message: string; fix: string; market?: string[] })[] };
export type DiagnosisReport = {
  live: boolean;
  file: string;
  appVersion: string | null;
  at: number | null;
  plugins: ExplainedDiagnosis[];
  devLog: { file: string; status: DevLogRecord | null; problems: DiagnosisProblem[] } | null;
};
export declare function diagnosisFile(dataDir: string): string;
export { DIAGNOSIS, DIAGNOSIS_NOTES, diagnosisNote, explainProblem, fillDiagnosis } from "@fuyu/plugin-base/diagnosis";
export type { DiagnosisCode, DiagnosisLevel, DiagnosisProblem, DiagnosisUse, DiagnosisUser, PluginDiagnosis } from "@fuyu/plugin-base/diagnosis";
export declare function readDiagnosis(options: { dataDir: string; id?: string | null; locale?: "en" | "zh-CN"; alive?: (pid: number) => boolean }): DiagnosisReport;
export type PluginDataReport = {
  id: string;
  folder: string;
  exists: boolean;
  files: { path: string; size: number; modified: number }[];
  bytes: number;
  settings: unknown;
  settingsError: string | null;
  secrets: string[];
  entry: { source: string | null; path: string | null; disabled: boolean } | null;
};
export declare function pluginDataFolder(dataDir: string, id: string): string;
export declare function secretsIndexFile(dataDir: string): string;
export declare function inspectPluginData(dataDir: string, id: string): PluginDataReport;
export declare function resetPluginData(options: {
  dataDir: string;
  id: string;
  out: { out(text: string): void; show(path: string): string };
  waitMs?: number;
}): Promise<PluginDataReport & { running: boolean; stopped: boolean }>;
export declare function openInspector(
  dataDir: string,
  options?: { debugProcess?: (pid: number) => void; alive?: (pid: number) => boolean },
): { pid: number; node: string | null; port: number };

export type PackageConfirmation = {
  readonly unreviewed: boolean;
  readonly displayName?: Localized;
  readonly description?: Localized;
  readonly nodeApis: readonly string[];
  readonly network: readonly string[];
  readonly provides: readonly string[];
  readonly replaces: readonly string[];
  readonly slots: readonly string[];
};

export type InspectedPackage = {
  readonly id: string;
  readonly version: string;
  readonly source: "market" | "manual";
  readonly digest: string;
  readonly sha256: string;
  readonly manifest: Record<string, unknown>;
  readonly files: readonly { path: string; data: Uint8Array }[];
  readonly confirmation: PackageConfirmation;
};

export type InstalledPackageResult = {
  readonly id: string;
  readonly version: string;
  readonly source: "market" | "manual";
  readonly root: string;
  readonly digest: string;
  readonly sha256: string;
  readonly confirmation: PackageConfirmation;
};

export declare const PACKAGES_SUBDIR: "packages";
export type PackageCheckOptions = {
  source?: "market" | "manual";
  allowManual?: boolean;
  /** Validate as an official plugin (`@fuyu/*`). Only callers that know the package is official set this. */
  official?: boolean;
  appVersion?: string;
  expectedSha256?: string;
  /** Reject the package unless its `package.json` name is exactly this (code `name-mismatch`). */
  expectedName?: string;
  /** Reject the package unless its `package.json` version is exactly this (code `version-mismatch`). */
  expectedVersion?: string;
};

export type StagedPackage = {
  readonly id: string;
  readonly version: string;
  readonly source: "market" | "manual";
  readonly digest: string;
  readonly sha256: string;
  readonly confirmation: PackageConfirmation;
  readonly disabled: boolean;
  readonly target: string;
  readonly dir: string;
};

export declare function inspectPackage(zipBuffer: Uint8Array | string, options?: PackageCheckOptions): InspectedPackage;
/** Check a package and write its files to a staging folder; nothing installed changes until `commitStaged`. */
export declare function stagePackage(
  zipBuffer: Uint8Array | string,
  options: PackageCheckOptions & { dir: string; revocations?: RevocationState | null; disabled?: boolean },
): StagedPackage;
/** Swap staged packages into place together; if any step fails, every package and `plugins.yml` go back to how they were. */
export declare function commitStaged(
  dir: string,
  staged: StagedPackage | readonly StagedPackage[],
  options?: { configFile?: string },
): InstalledPackageResult[];
export declare function discardStaged(staged: readonly StagedPackage[]): void;
export declare function installPackage(
  zipBuffer: Uint8Array | string,
  options: PackageCheckOptions & {
    dir: string;
    revocations?: RevocationState | null;
    disabled?: boolean;
    configFile?: string;
  },
): InstalledPackageResult;
export declare function uninstallPackage(
  dir: string,
  id: string,
  options?: { configFile?: string; removeData?: boolean },
): { id: string; removed: boolean };
export declare function applyRevocationsToDir(
  dir: string,
  revocations: RevocationState | null,
  options?: { installed?: readonly { id: string; version: string; source?: string }[]; configFile?: string },
): { disabled: string[]; warned: { id: string; version: string; reasons: Localized[] }[] };
