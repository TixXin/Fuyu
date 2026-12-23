declare const process: {
  readonly platform: string;
  readonly env: Record<string, string | undefined>;
};

declare module "node:child_process" {
  export interface SpawnOptions {
    detached?: boolean;
    stdio?: "ignore" | "inherit" | "pipe" | Array<"ignore" | "inherit" | "pipe">;
    windowsHide?: boolean;
    windowsVerbatimArguments?: boolean;
  }
  export interface Readable {
    setEncoding(encoding: "utf8"): void;
    on(event: "data", listener: (chunk: string) => void): this;
    removeAllListeners(): this;
    destroy(): void;
  }
  export interface ChildProcess {
    readonly stdout: Readable | null;
    readonly stderr: Readable | null;
    on(event: "error", listener: (error: Error & { code?: string }) => void): this;
    on(event: "close" | "exit", listener: (code: number | null) => void): this;
    kill(): boolean;
    unref(): void;
  }
  export function spawn(command: string, args: readonly string[], options?: SpawnOptions): ChildProcess;
}

declare module "node:fs" {
  export interface Dirent {
    readonly name: string;
    isDirectory(): boolean;
    isSymbolicLink(): boolean;
  }
  export interface Stats {
    readonly size: number;
    readonly mtimeMs: number;
    readonly ino: number;
    readonly dev: number;
    readonly mode: number;
    isDirectory(): boolean;
    isFile(): boolean;
    isSymbolicLink(): boolean;
  }
  export interface FSWatcher {
    close(): void;
    unref?(): void;
    on(event: "error", listener: () => void): this;
  }
  export function existsSync(path: string): boolean;
  export function mkdirSync(path: string, options?: { recursive?: boolean }): string | undefined;
  export function readFileSync(path: string, encoding: "utf8"): string;
  export function writeFileSync(path: string, data: string, encoding?: "utf8"): void;
  export function readdirSync(path: string): string[];
  export function readdirSync(path: string, options: { withFileTypes: true }): Dirent[];
  export function statSync(path: string): Stats;
  export function lstatSync(path: string, options: { throwIfNoEntry: false }): Stats | undefined;
  export function realpathSync(path: string): string;
  export function renameSync(oldPath: string, newPath: string): void;
  export function rmSync(path: string, options?: { recursive?: boolean; force?: boolean }): void;
  export function watch(filename: string, listener?: (eventType: string, filename: string | null) => void): FSWatcher;
}

declare module "node:fs/promises" {
  import type { Stats } from "node:fs";
  export interface FileHandle {
    sync(): Promise<void>;
    close(): Promise<void>;
  }
  export function chmod(path: string, mode: number): Promise<void>;
  export function lstat(path: string): Promise<Stats>;
  export function stat(path: string): Promise<Stats>;
  export function open(path: string, flags: string): Promise<FileHandle>;
  export function readdir(path: string): Promise<string[]>;
  export function readlink(path: string): Promise<string>;
  export function rmdir(path: string): Promise<void>;
  export function unlink(path: string): Promise<void>;
  export function cp(src: string, dest: string, options?: { recursive?: boolean; force?: boolean; errorOnExist?: boolean; preserveTimestamps?: boolean; verbatimSymlinks?: boolean }): Promise<void>;
  export function rename(oldPath: string, newPath: string): Promise<void>;
  export function rm(path: string, options?: { recursive?: boolean; force?: boolean }): Promise<void>;
}

declare module "node:path" {
  export const sep: string;
  export function basename(path: string): string;
  export function dirname(path: string): string;
  export function extname(path: string): string;
  export function join(...paths: string[]): string;
  export function parse(path: string): { root: string; dir: string; base: string; ext: string; name: string };
  export function relative(from: string, to: string): string;
  export function resolve(...paths: string[]): string;
}

declare module "fuyu-plugin/ui" {
  export * from "@fuyu/plugin-base/client/ui";
}

declare module "cordis" {
  interface Context {
    readonly dataDir: string;
    effect(execute: () => () => void, label?: string): () => Promise<void>;
  }
}
