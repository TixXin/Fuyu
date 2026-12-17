declare module "node:fs" {
  export function existsSync(path: string): boolean;
  export function mkdirSync(path: string, options?: { recursive?: boolean }): string | undefined;
  export function readFileSync(path: string | URL, encoding: "utf8"): string;
  export function writeFileSync(path: string, data: string, encoding?: "utf8"): void;
  export function renameSync(from: string, to: string): void;
  export function openSync(path: string, flags: "r" | "w" | number): number;
  export function accessSync(path: string, mode?: number): void;
  export const constants: { O_RDONLY: number; X_OK: number };
  export interface BigIntStats {
    dev: bigint;
    ino: bigint;
    size: bigint;
    nlink: bigint;
    mtimeNs: bigint;
    isDirectory(): boolean;
    isFile(): boolean;
    isSymbolicLink(): boolean;
  }
  export function fstatSync(fd: number, options: { bigint: true }): BigIntStats;
  export function closeSync(fd: number): void;
  export function writeSync(fd: number, data: Uint8Array): number;
  export function readSync(fd: number, buffer: Uint8Array, offset: number, length: number, position: number): number;
  export function statSync(path: string): { size: number; isDirectory(): boolean; isFile(): boolean; mtimeMs: number };
  export function lstatSync(path: string, options: { bigint: true }): BigIntStats;
  export function lstatSync(path: string): { size: number; isDirectory(): boolean; isFile(): boolean; isSymbolicLink(): boolean; mtimeMs: number };
  export function realpathSync(path: string): string;
  export function readlinkSync(path: string): string;
  export function readdirSync(path: string): string[];
  export function rmSync(path: string, options?: { force?: boolean; recursive?: boolean }): void;
  export function rmdirSync(path: string): void;
}

declare module "node:child_process" {
  export interface ChildReadable {
    on(event: "data", listener: (chunk: Uint8Array) => void): void;
    on(event: "error", listener: (error: Error) => void): void;
    destroy(): void;
  }
  export interface ChildProcess {
    stdout: ChildReadable | null;
    stderr: ChildReadable | null;
    exitCode: number | null;
    signalCode: string | null;
    kill(signal?: string): boolean;
    on(event: "error", listener: (error: Error & { code?: string }) => void): void;
    on(event: "close", listener: (code: number | null, signal: string | null) => void): void;
  }
  export function spawn(
    command: string,
    args: readonly string[],
    options: {
      cwd?: string;
      env?: Record<string, string>;
      shell?: false;
      windowsHide?: boolean;
      stdio?: ["ignore", "pipe", "pipe"];
      timeout?: number;
    },
  ): ChildProcess;
}

declare module "node:path" {
  export const sep: string;
  export const delimiter: string;
  export function isAbsolute(path: string): boolean;
  export function relative(from: string, to: string): string;
  export function dirname(path: string): string;
  export function join(...paths: string[]): string;
  export function resolve(...paths: string[]): string;
}

declare module "node:url" {
  export function fileURLToPath(url: string | URL): string;
}

declare module "node:os" {
  export function hostname(): string;
  export function tmpdir(): string;
  export function homedir(): string;
}

declare module "cordis" {
  interface Context {
    readonly dataDir: string;
    effect(execute: () => () => void, label?: string): () => Promise<void>;
  }
}
