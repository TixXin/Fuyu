declare module "node:fs" {
  export function existsSync(path: string): boolean;
  export function mkdirSync(path: string, options?: { recursive?: boolean; mode?: number }): string | undefined;
  export function readFileSync(path: string | URL, encoding: "utf8"): string;
  export function writeFileSync(path: string | number, data: string, encoding?: "utf8"): void;
  export function renameSync(from: string, to: string): void;
  export function openSync(path: string, flags: "r" | "w" | number, mode?: number): number;
  export function chmodSync(path: string, mode: number): void;
  export function closeSync(fd: number): void;
  export function fsyncSync(fd: number): void;
  export function writeSync(fd: number, data: Uint8Array): number;
  export function readSync(fd: number, buffer: Uint8Array, offset: number, length: number, position: number): number;
  export function statSync(path: string): { size: number; isDirectory(): boolean; isFile(): boolean; mtimeMs: number };
  export function readdirSync(path: string): string[];
  export function rmSync(path: string, options?: { force?: boolean; recursive?: boolean }): void;
  export function rmdirSync(path: string): void;
}

declare module "node:path" {
  export const sep: string;
  export function dirname(path: string): string;
  export function join(...paths: string[]): string;
  export function resolve(...paths: string[]): string;
}

declare module "node:url" {
  export function fileURLToPath(url: string | URL): string;
}

declare module "node:os" {
  export function hostname(): string;
}

declare module "cordis" {
  interface Context {
    readonly dataDir: string;
    effect(execute: () => () => void, label?: string): () => Promise<void>;
  }
}
