import type { SessionEdit } from "./sessionEdits.ts";

export const FILE_LIST_RENDER = { initialNumToRender: 2, maxToRenderPerBatch: 2, windowSize: 5 } as const;

export function firstScreenLines(edits: readonly SessionEdit[]): number {
  return edits.slice(0, FILE_LIST_RENDER.initialNumToRender).reduce((sum, edit) => sum + edit.lines.length, 0);
}

export function mountedLinesCap(edits: readonly SessionEdit[]): number {
  const window = FILE_LIST_RENDER.initialNumToRender + FILE_LIST_RENDER.maxToRenderPerBatch * FILE_LIST_RENDER.windowSize;
  return edits.slice(0, window).reduce((sum, edit) => sum + edit.lines.length, 0);
}
