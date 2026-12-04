import type { Stats } from './entry.ts';
/** Checks a version given to a conditional operation before any I/O. */
export declare function checkVersion(value: unknown): asserts value is string | undefined;
/**
 * Checks the entry at `url`, as found by the metadata of a provider with the
 * capability `conditional.stat`, against the version `ifMatch`. A missing
 * entry, an entry other than a file and another version fail with
 * `VersionMismatch`. A file without a version breaks the contract of the
 * capability, and fails with `Unknown`.
 */
export declare function matchVersion(url: URL, stats: Stats | undefined, ifMatch: string, prefix: string): void;
