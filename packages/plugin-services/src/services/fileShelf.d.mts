import type { ServiceDefinition } from "../define.mjs";
import type { FileShelfDragResult, FileShelfSnapshot } from "../generated/rust.mjs";

export type { FileShelfDragResult, FileShelfEntry, FileShelfSnapshot } from "../generated/rust.mjs";

export type FileShelfMethods = {
  list(): FileShelfSnapshot;
  add(params: { paths: string[] }): FileShelfSnapshot;
  /** Starts a native OS file drag for 1-20 existing absolute local paths from the island window. */
  drag(params: { paths: string[] }): FileShelfDragResult;
};

/** @since 0.3.11 */
export const fileShelfV1: ServiceDefinition<FileShelfMethods, {}, {}>;
