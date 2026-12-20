export function createDraftStore() {
  const drafts = new Map<string, string>();
  return {
    get: (key: string): string => drafts.get(key) ?? "",
    set: (key: string, text: string): void => {
      if (text) drafts.set(key, text);
      else drafts.delete(key);
    },
    size: (): number => drafts.size,
  };
}

export const composerDrafts = createDraftStore();
