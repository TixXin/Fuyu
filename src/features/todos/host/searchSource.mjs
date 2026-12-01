const LABEL = { "zh-CN": "待办", en: "Todos" };
const SCHEDULED = { "zh-CN": "计划于", en: "Planned for" };
const DUE = { "zh-CN": "截止", en: "Due" };
const pick = (text, locale) => (locale === "en" ? text.en : text["zh-CN"]);

export const TODOS_SOURCE = "todos";

export function todoSearchItems(day, locale) {
  const items = [];
  for (const todo of Array.isArray(day?.todos) ? day.todos : []) {
    if (!todo || todo.completed || typeof todo.id !== "string" || typeof todo.title !== "string") continue;
    const parts = [todo.project, todo.deadline ? `${pick(DUE, locale)} ${todo.deadline}` : null].filter(Boolean);
    items.push({ id: todo.id, title: todo.title, ...(parts.length ? { subtitle: parts.join(" · ") } : {}), icon: "list-todo" });
  }
  for (const todo of Array.isArray(day?.scheduled) ? day.scheduled : []) {
    if (!todo || typeof todo.id !== "string" || typeof todo.title !== "string") continue;
    items.push({ id: todo.id, title: todo.title, subtitle: `${pick(SCHEDULED, locale)} ${todo.date}`, icon: "calendar" });
  }
  return items;
}

export function todoSearchSource(call) {
  return {
    id: TODOS_SOURCE,
    label: LABEL,
    icon: "list-todo",
    order: 60,
    cacheMs: 0,
    items: async ({ locale }) => todoSearchItems(await call("list", {}), locale),
    run: () => ({ page: "todo" }),
  };
}
