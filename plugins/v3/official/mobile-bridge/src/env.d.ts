declare module "node:fs" {
  export function existsSync(path: string): boolean;
  export function mkdirSync(path: string, options?: { recursive?: boolean }): string | undefined;
  export function readFileSync(path: string, encoding: "utf8"): string;
  export function writeFileSync(path: string, data: string, encoding?: "utf8"): void;
  export function renameSync(from: string, to: string): void;
}

declare module "node:path" {
  export function join(...paths: string[]): string;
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
