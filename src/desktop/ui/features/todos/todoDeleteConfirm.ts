export type TodoConfirmTarget =
  | { readonly kind: "todo"; readonly id: string }
  | { readonly kind: "scheduled"; readonly id: string }
  | { readonly kind: "clearDone" };

export function isSameConfirmTarget(a: TodoConfirmTarget | null, b: TodoConfirmTarget | null): boolean {
  if (!a || !b || a.kind !== b.kind) return a === b;
  return a.kind === "clearDone" || (b.kind !== "clearDone" && a.id === b.id);
}

export function stepConfirmTarget(current: TodoConfirmTarget | null, target: TodoConfirmTarget) {
  return isSameConfirmTarget(current, target)
    ? { next: null, confirmed: true }
    : { next: target, confirmed: false };
}

export function keepValidConfirmTarget(
  current: TodoConfirmTarget | null,
  pageMode: string,
  todos: readonly { readonly id: string; readonly completed: boolean }[],
  scheduledTodos: readonly { readonly id: string }[],
): TodoConfirmTarget | null {
  if (!current) return null;
  if (current.kind === "todo") return pageMode === "today" && todos.some((item) => item.id === current.id) ? current : null;
  if (current.kind === "clearDone") return pageMode === "today" && todos.some((item) => item.completed) ? current : null;
  return pageMode === "upcoming" && scheduledTodos.some((item) => item.id === current.id) ? current : null;
}
