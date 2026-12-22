export function startShelfCleanup(deps: { clear: () => void; onForget: (listener: () => void) => () => void; pairedCount: () => number }): () => void {
  deps.clear();
  return deps.onForget(() => {
    if (deps.pairedCount() === 0) deps.clear();
  });
}
