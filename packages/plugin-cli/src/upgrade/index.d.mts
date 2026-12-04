export interface UpgradeProject {
  dir: string;
  appKey: string;
  /** package.json, parsed; a migration changes it in place and `upgrade` writes it once at the end (not on a dry run). */
  pkg: Record<string, any>;
}
export interface Migration {
  id: string;
  file: string;
  /** Changes the project if it needs this migration and returns one line per change; returns [] when there is nothing to do. */
  run(project: UpgradeProject): string[];
}
export declare const MIGRATIONS: readonly Migration[];
export declare const SDK_PACKAGE: "fuyu-plugin";
export declare class UpgradeRefused extends Error {}
export interface UpgradeOptions {
  dryRun?: boolean;
  /** Upgrade even with uncommitted changes or outside git. */
  force?: boolean;
  appKey?: string;
  /** Defaults to this fuyu-plugin's version. */
  sdkVersion?: string;
  migrations?: readonly Migration[];
}
export interface UpgradeResult {
  dir: string;
  name: string | null;
  sdkVersion: string;
  dryRun: boolean;
  changes: { step: string; file: string; summary: string }[];
  notes: string[];
  /** The fuyu-plugin dependency changed, so `npm install` is due. */
  install: boolean;
}
/** Raises the fuyu-plugin dependency, refreshes the AGENTS.md block and runs MIGRATIONS in order. Throws UpgradeRefused on uncommitted changes unless `force`. */
export declare function upgrade(dir: string, options?: UpgradeOptions): UpgradeResult;
/** The files `git status` lists as changed under `dir`, or null outside a git repository. */
export declare function uncommitted(dir: string): string[] | null;
