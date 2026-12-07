import { Dict } from 'cosmokit';
import type { Entry } from './entry.ts';
declare module './entry.ts' {
    interface EntryOptions {
        isolate?: Dict<true | string> | null;
    }
    interface Entry {
        realm: LocalRealm;
    }
}
export declare class LocalRealm {
    private entry;
    private store;
    constructor(entry: Entry);
    access(key: string): symbol;
}
/** The symbol of a service in a global realm, shared by every entry with the same label. */
export declare function accessGlobal(key: string, label: string): symbol;
/**
 * Apply the isolation of an entry to its context. `next` reloads the entry
 * in the new isolation, after which the impls that go with the entry are
 * transferred and the affected fibers are notified.
 */
export declare function patchIsolate(entry: Entry, next: () => Promise<void>): Promise<void>;
