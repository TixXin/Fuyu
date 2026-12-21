declare module "node:crypto" {
  export interface Hmac {
    update(data: string): this;
    digest(encoding: "hex"): string;
  }
  export function createHmac(algorithm: string, key: string): Hmac;
  export function randomBytes(size: number): { toString(encoding: "hex"): string };
}

declare module "node:fs" {
  export function existsSync(path: string): boolean;
  export function mkdirSync(path: string, options?: { recursive?: boolean }): string | undefined;
  export function readFileSync(path: string, encoding: "utf8"): string;
  export function renameSync(oldPath: string, newPath: string): void;
  export function writeFileSync(path: string, data: string, encoding?: "utf8"): void;
}

declare module "node:path" {
  export function join(...paths: string[]): string;
}

declare module "cordis" {
  interface Context {
    readonly dataDir: string;
  }
}
