import type { ScheduledTodoEntry, TodoEntry } from "@fuyu/plugin-services";

export type TodoDay = { todos: TodoEntry[]; scheduled: ScheduledTodoEntry[] };

export type TodoDaySource = {
  list: () => Promise<TodoDay>;
  onChanged: (listener: () => void) => () => unknown;
  onServices: (listener: () => void) => () => unknown;
  ready: () => boolean;
};

export function followTodoDay(source: TodoDaySource, show: (day: TodoDay | null) => void): () => void {
  let live = true;
  let asked = 0;
  const load = () => {
    const mine = ++asked;
    const answer = (day: TodoDay | null) => {
      if (live && mine === asked) show(day);
    };
    source.list().then(
      ({ todos, scheduled }) => answer({ todos, scheduled }),
      () => answer(null),
    );
  };
  load();
  const offChanged = source.onChanged(load);
  const offServices = source.onServices(() => {
    if (source.ready()) load();
  });
  return () => {
    live = false;
    void offChanged();
    void offServices();
  };
}
