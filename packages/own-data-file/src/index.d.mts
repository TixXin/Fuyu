export declare const REREAD_MS: number;
export declare const SETTLE_MS: number;
export declare const LONGEST_WAIT_MS: number;

export interface ReadOwnFile<T> {
  state: "ok" | "missing" | "unreadable" | "damaged";
  value: T | null;
  restored: boolean;
  fresh: boolean;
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
  saveLight(data: unknown): void;
  editing<H extends (method: string, handler: any) => unknown>(clients: { handle: H }): (method: string, handler: Parameters<H>[1], options?: { whole?: boolean }) => ReturnType<H>;
}

export interface SettlingFile<T> extends OwnFile<T> {
  saveSoon(data: unknown): Promise<void>;
  flush(): void;
}

export interface OwnFileOptions<T> {
  parse(raw: unknown): T;
  locale(): string;
  every(run: () => void, ms: number): () => unknown;
  back(loaded: LoadedFile<T>): void;
}

export declare function refusedWrite(locale: string): Error & { code: string };
export declare function storedObject(raw: unknown, listKey?: string): Record<string, unknown>;
export declare function replaceFile(path: string, text: string, durable: boolean): void;
export declare function readOwnFile<T>(path: string, parse: (raw: unknown) => T): ReadOwnFile<T>;
export declare function writeOwnFile<T>(path: string, data: unknown, options: { parse(raw: unknown): T; locale: string; light?: boolean }): void;
export declare function openOwnFile<T>(path: string, options: OwnFileOptions<T> & { later(run: () => void, ms: number): () => unknown }): SettlingFile<T>;
export declare function openOwnFile<T>(path: string, options: OwnFileOptions<T>): OwnFile<T>;
