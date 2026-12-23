const drafts = new Map<string, string>();

export function subtaskDraft(todoId: string): string {
  return drafts.get(todoId) ?? "";
}

export function keepSubtaskDraft(todoId: string, text: string) {
  if (text.trim()) drafts.set(todoId, text);
  else drafts.delete(todoId);
}

export function takeGoneSubtaskDrafts(todos: readonly { id: string }[]): [string, string][] {
  const here = new Set(todos.map((todo) => todo.id));
  const gone = [...drafts].filter(([id]) => !here.has(id));
  for (const [id] of gone) drafts.delete(id);
  return gone;
}
