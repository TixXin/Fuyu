export type DroppedFilesListener = (paths: string[]) => void;

const listeners = new Set<DroppedFilesListener>();

export function submitDroppedFiles(paths: readonly string[]) {
  if (paths.length === 0) return;
  for (const listener of [...listeners]) listener([...paths]);
}

export function onDroppedFiles(listener: DroppedFilesListener): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}
