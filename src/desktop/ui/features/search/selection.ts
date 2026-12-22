export type RowSelection = { index: number; key: string | null };

export const FIRST_ROW: RowSelection = { index: 0, key: null };

export function rowAt(keys: readonly string[], index: number): RowSelection {
  return { index, key: keys[index] ?? null };
}

export function selectedRow(selection: RowSelection, keys: readonly string[]): number {
  if (keys.length === 0) return -1;
  const found = selection.key === null ? -1 : keys.indexOf(selection.key);
  return found >= 0 ? found : Math.min(selection.index, keys.length - 1);
}
