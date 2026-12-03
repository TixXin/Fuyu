import type { SigningKeyObject } from "@fuyu/plugin-manifest";
import type { CheckResult, Issue } from "./index.mjs";

export declare const MARKET_REPOSITORY: "TixXin/fuyu-plugins";
export declare const MARKET_BRANCH: "main";
export declare class PublishError extends Error {}

export interface SignedCommit {
  name: string;
  version: string;
  repository: string;
  commit: string;
  authorSignature: { keyId: string; signature: string };
  publicKey: string;
}

export interface MarketFile {
  name: string;
  path?: string;
  authorKeys: { keyId: string; publicKey: string }[];
  versions: { version: string; repository: string; commit: string; authorSignature: { keyId: string; signature: string } }[];
}

/** What `publish` needs from GitHub; `createGitHub()` does it with the gh command line. */
export interface MarketGitHub {
  available(): boolean;
  login(): string;
  canPush(repo: string): boolean;
  hasCommit(repo: string, sha: string): boolean;
  readFile(repo: string, path: string, ref?: string): { sha: string; text: string } | null;
  fork(repo: string): Promise<string>;
  branchSha(repo: string, branch: string): string;
  createBranch(repo: string, branch: string, sha: string): unknown;
  putFile(repo: string, path: string, file: { text: string; message: string; branch: string; sha?: string }): unknown;
  openPullRequest(repo: string, request: { head: string; base: string; title: string; body: string }): string;
}

export interface PublishOptions {
  privateKey: SigningKeyObject;
  /** The commit to publish, `HEAD` by default; it must be on GitHub. */
  commit?: string;
  /** Check and sign, but write nothing and open nothing. */
  dryRun?: boolean;
  /** Write the market file here instead of opening a pull request. */
  out?: string;
  /** Run `check --market` first (default true). */
  check?: boolean;
  /** The market repository, `TixXin/fuyu-plugins` by default. */
  market?: string;
  official?: boolean;
  appKey?: string;
  github?: MarketGitHub;
  log?: (text: string) => void;
}

export interface PublishResult {
  ok: boolean;
  stage?: "check";
  signed?: SignedCommit;
  market?: string;
  /** `plugins/v3/<scope>/<name>.json` */
  target?: string;
  /** The market file with the new version appended. */
  text?: string;
  first?: boolean;
  request?: { title: string; body: string };
  checked: CheckResult | null;
  warnings: Issue[];
  /** The pull request, when one was opened. */
  url?: string | null;
  /** Where the market file was written, with `out` or without gh. */
  file?: string | null;
}

export declare function submissionPath(name: string): string;
export declare function mergeSubmission(existing: MarketFile | null, signed: SignedCommit, path: string): { file: MarketFile; first: boolean; notes: string[] };
export declare function submissionText(file: MarketFile): string;
/**
 * Check the plugin, sign the pushed commit and open a pull request on the market that appends this version to
 * `plugins/v3/<scope>/<name>.json`, forking the market when you cannot push to it. Needs the gh command line,
 * logged in; without it the market file is written for a manual pull request.
 */
export declare function publish(dir: string, options: PublishOptions): Promise<PublishResult>;
export declare function createGitHub(run?: (args: string[], input?: string) => { status: number; stdout: string; stderr: string }): MarketGitHub;
