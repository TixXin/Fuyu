declare module "node:fs" {
  export function readFileSync(path: string, encoding: "utf8"): string;
  export function readdirSync(path: string): string[];
  export function unlinkSync(path: string): void;
}

declare module "node:path" {
  export function join(...paths: string[]): string;
}

declare module "cordis" {
  interface Context {
    readonly dataDir: string;
  }
}
