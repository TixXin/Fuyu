declare module "node:path" {
  export function join(...paths: string[]): string;
}

declare module "cordis" {
  interface Context {
    readonly dataDir: string;
  }
}
