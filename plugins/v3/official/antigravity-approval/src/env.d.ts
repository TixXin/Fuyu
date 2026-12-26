declare module "node:fs" {
  export function chmodSync(path: string, mode: number): void;
  export function existsSync(path: string): boolean;
  export function mkdirSync(path: string, options?: { recursive?: boolean }): string | undefined;
  export function readFileSync(path: string, encoding: "utf8"): string;
  export function renameSync(oldPath: string, newPath: string): void;
  export function rmSync(path: string, options?: { recursive?: boolean; force?: boolean }): void;
  export function writeFileSync(path: string, data: string, options?: "utf8" | { encoding: "utf8"; mode: number }): void;
}

declare module "node:path" {
  export function join(...paths: string[]): string;
}

declare module "node:os" {
  export function homedir(): string;
}

declare module "node:crypto" {
  interface Digest {
    update(data: string): Digest;
    digest(encoding: "hex"): string;
  }
  export function createHash(algorithm: "sha256"): Digest;
  export function createHmac(algorithm: "sha256", key: string): Digest;
  export function randomBytes(size: number): { toString(encoding: "hex"): string };
  export function timingSafeEqual(a: Uint8Array, b: Uint8Array): boolean;
}

declare module "node:http" {
  export interface IncomingMessage {
    method?: string;
    url?: string;
    headers: Record<string, string | string[] | undefined>;
    on(event: "data", listener: (chunk: Buffer) => void): this;
    on(event: "end", listener: () => void): this;
    on(event: "error", listener: (error: Error) => void): this;
    destroy(): void;
  }
  export interface ServerResponse {
    writeHead(status: number, headers?: Record<string, string>): this;
    end(body?: string): void;
    on(event: "close" | "finish", listener: () => void): this;
  }
  export interface Server {
    listen(port: number, host: string, callback: () => void): this;
    once(event: "error", listener: (error: Error) => void): this;
    address(): { port: number } | string | null;
    close(callback: () => void): this;
  }
  export function createServer(handler: (req: IncomingMessage, res: ServerResponse) => void): Server;
}

declare const process: { execPath: string; platform: string; pid: number; env: Record<string, string | undefined> };

declare class Buffer extends Uint8Array {
  static from(text: string): Buffer;
  static concat(chunks: Buffer[]): Buffer;
  toString(encoding?: "utf8"): string;
}

declare module "cordis" {
  interface Context {
    readonly dataDir: string;
    effect(execute: () => () => void, label?: string): () => Promise<void>;
  }
}
