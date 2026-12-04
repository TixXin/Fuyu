import type { ReadOptions } from './ref.ts';
/** Appends a slice relative to the last one, without reading the file. */
export declare function appendSlice(slices: readonly ReadOptions[], start: number, end?: number): readonly ReadOptions[];
/** Resolves each slice against the length selected by the preceding slice. */
export declare function resolveSlices(slices: readonly ReadOptions[], size: number): ReadOptions;
/** Applies one Blob-style slice to a sequential stream. */
export declare function sliceStream(source: ReadableStream<Uint8Array>, { start, end }: ReadOptions): ReadableStream<Uint8Array>;
