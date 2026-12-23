import { renameSync } from "node:fs";
import { join } from "node:path";
import { DesktopGateway, type Identity } from "../../../../../packages/mobile-client/src/index.mjs";
import { startDirectServer } from "../../../../../packages/mobile-client/src/node/index.mjs";
import { BOOK_FILE, BookError, readBook, storedBook, type DeviceBook } from "./store.ts";

const RETRY_MS = [300, 700, 1500];
export const RECORDS_UNREADABLE = "records-unreadable";

export class BookKeeper {
  book: DeviceBook | null = null;
  failure: BookError | null = null;
  private readonly dir: string;
  private readonly wait: (ms: number) => Promise<unknown>;
  private readonly warn: (message: string) => void;

  constructor(dir: string, wait: (ms: number) => Promise<unknown>, warn: (message: string) => void) {
    this.dir = dir;
    this.wait = wait;
    this.warn = warn;
  }

  async open(): Promise<DeviceBook> {
    if (this.book) return this.book;
    if (this.failure) throw this.failure;
    try {
      this.book = readBook(this.dir);
      return this.book;
    } catch (error) {
      if (!(error instanceof BookError)) throw error;
      return this.retry(error);
    }
  }

  recover(): boolean {
    if (this.failure?.code !== "BOOK_UNREADABLE") return false;
    try {
      this.book = storedBook(this.dir);
    } catch {
      return false;
    }
    if (!this.book) return false;
    this.failure = null;
    return true;
  }

  private async retry(first: BookError): Promise<DeviceBook> {
    let last = first;
    for (const ms of RETRY_MS) {
      await this.wait(ms);
      try {
        const stored = storedBook(this.dir);
        if (stored) {
          this.book = stored;
          return stored;
        }
        last = new BookError("BOOK_UNREADABLE", `${BOOK_FILE} went away while it was being read`);
      } catch (error) {
        if (!(error instanceof BookError)) throw error;
        last = error;
      }
    }
    this.failure = last;
    this.warn(`the list of paired phones could not be read, nothing is written over it (${last.message})`);
    if (last.code === "BOOK_DAMAGED") this.setAside();
    throw last;
  }

  private setAside(): void {
    const kept = `${BOOK_FILE}.damaged-${Date.now()}`;
    try {
      renameSync(join(this.dir, BOOK_FILE), join(this.dir, kept));
      this.warn(`the damaged list was kept as ${kept}`);
    } catch (error) {
      this.warn(`the damaged list stays where it is, it could not be renamed (${(error as Error).message})`);
    }
  }
}

export async function startRefusing(options: { identity: Identity; port: number; warn: (message: string) => void }): Promise<(() => Promise<void>) | null> {
  const gateway = new DesktopGateway({ identity: options.identity, desktop: { id: "" }, refuse: RECORDS_UNREADABLE });
  const server = startDirectServer({ gateway, desktopId: null, host: "0.0.0.0", port: options.port });
  try {
    await server.ready;
    return () => server.close();
  } catch (error) {
    options.warn(`phones cannot be told that the pairing records are unreadable (${(error as Error).message})`);
    await server.close();
    return null;
  }
}
