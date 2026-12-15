export type TranslationPanelDraft = {
  input: string;
  output: string;
  error: string;
  isLoading: boolean;
  didCopy: boolean;
};

const EMPTY_DRAFT: TranslationPanelDraft = {
  input: "",
  output: "",
  error: "",
  isLoading: false,
  didCopy: false,
};

let draft: TranslationPanelDraft = EMPTY_DRAFT;
const listeners = new Set<() => void>();

export const panelRequestId = { current: 0 };

function emit() {
  listeners.forEach((listener) => listener());
}

export function getPanelDraft(): TranslationPanelDraft {
  return draft;
}

export function updatePanelDraft(patch: Partial<TranslationPanelDraft>) {
  const next = { ...draft, ...patch };
  if (
    next.input === draft.input
    && next.output === draft.output
    && next.error === draft.error
    && next.isLoading === draft.isLoading
    && next.didCopy === draft.didCopy
  ) {
    return;
  }
  draft = next;
  emit();
}

export function resetPanelDraft() {
  panelRequestId.current += 1;
  if (draft === EMPTY_DRAFT) return;
  draft = EMPTY_DRAFT;
  emit();
}

export function subscribePanelDraft(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function hasTranslationContent(state: Pick<TranslationPanelDraft, "input" | "output">): boolean {
  return state.input.trim().length > 0 || state.output.trim().length > 0;
}
