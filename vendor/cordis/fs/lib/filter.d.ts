import type { WatchFilter } from './watcher.ts';
/**
 * Convert `filter` of `WatchOptions` into a predicate on the paths below the
 * watched directory, relative to it and separated by `/`. A predicate is
 * returned as it is. An entry of an array that leads outside the watched
 * directory throws a `TypeError`.
 */
export declare function createFilter(filter: WatchFilter): (path: string, isDirectory: boolean) => boolean;
