export declare const REREAD_MS: number;

export interface ReadOwnFile<T> {
  state: "ok" | "missing" | "unreadable" | "damaged";
  value: T | null;
  restored: boolean;
  kept: string | null;
  problem: Error | null;
}

export interface LoadedFile<T> {
  value: T | null;
  fresh: boolean;
}

export interface OwnFile<T> {
  load(): LoadedFile<T>;
  waiting(): boolean;
  save(data: unknown): void;
  editing<H extends (...args: never[]) => unknown>(clients: { handle: H }): H;
}

export interface OwnFileOptions<T> {
  parse(raw: unknown): T;
  locale(): string;
  every(run: () => void, ms: number): () => unknown;
  back(loaded: LoadedFile<T>): void;
}

export declare function refusedWrite(locale: string): Error & { code: string };
export declare function storedObject(raw: unknown, listKey?: string): Record<string, unknown>;
export declare function readOwnFile<T>(path: string, parse: (raw: unknown) => T): ReadOwnFile<T>;
export declare function writeOwnFile<T>(path: string, data: unknown, options: { parse(raw: unknown): T; locale: string }): void;
export declare function openOwnFile<T>(path: string, options: OwnFileOptions<T>): OwnFile<T>;
