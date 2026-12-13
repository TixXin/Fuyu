import { useCallback, useEffect, useMemo, type Dispatch, type SetStateAction } from "react";
import { useTranslation } from "../../../i18n";
import type { IslandSettings } from "../../../lib/settings/types";
import { defineSlot } from "../../plugin-kernel/slots";
import { useIslandAction, useIslandContributed, useIslandContributions } from "../../plugin-kernel/useIslandContributions";
import { useTextRanks } from "../../plugin-kernel/useTextRanks";
import { listenTodoNotificationOpened } from "../api";
import { activeSubtaskOf } from "../activeTodos.ts";
import { todoFileData } from "../todoStore";
import type { TodoItem } from "../types";
import { useCollapsedTodo } from "../useCollapsedTodo";
import { useTodoHostEvent } from "../useTodoHostEvent";
import { useTodos } from "../useTodos";
import { todoLine, todosIsland } from "./islandState";
import { OWNER } from "./owner.ts";
import { OPEN_TODOS_ACTION } from "./widgets.ts";
import { announceTodosChanged, todoApi } from "./todoApi";
import { todoLineContributions } from "./todoLines";
import { useTodoQuickAddRunner } from "./useTodoQuickAddRunner";

type RunnerProps = {
  mode: string;
  page: string;
  isTucked: boolean;
  barText: boolean;
  settings: IslandSettings;
  setSettings: Dispatch<SetStateAction<IslandSettings>>;
  openEnabledPage: (page: "todo") => void;
  collapseIsland: () => void;
  openSettings: (section: "savePath") => void;
};

const NO_TODOS: TodoItem[] = [];
const runnerSlot = defineSlot<RunnerProps>("island.runner/v1");

function TodosRunner({ mode, page, isTucked, barText, settings, setSettings, openEnabledPage, collapseIsland, openSettings }: RunnerProps) {
  const t = useTranslation();
  const openSavePathSettings = useCallback(() => openSettings("savePath"), [openSettings]);
  const saveProjects = useCallback((todoProjects: IslandSettings["todoProjects"]) => {
    setSettings((current) => ({ ...current, todoProjects }));
  }, [setSettings]);
  const on = settings.todoEnabled;
  const gameQuiet = useMemo(
    () => ({ gameDoNotDisturb: settings.gameDoNotDisturb, gameModeApps: settings.gameModeApps }),
    [settings.gameDoNotDisturb, settings.gameModeApps],
  );
  const { todos, activeTodoId, apiHandlers, notebookProps, addTodoOn } = useTodos({
    carryOverIncompleteTodos: settings.carryOverIncompleteTodos,
    remindersEnabled: on,
    gameQuiet,
    projects: settings.todoProjects,
    onProjectsChange: saveProjects,
    onStartTodo: collapseIsland,
    onMissingSaveDirectory: openSavePathSettings,
  });
  const openTodos = useCallback(() => {
    if (notebookProps.pageMode !== "today") notebookProps.onShowToday();
    openEnabledPage("todo");
  }, [notebookProps, openEnabledPage]);
  useEffect(() => {
    if (!on) return;
    let active = true;
    const stop = listenTodoNotificationOpened(() => {
      if (active) openTodos();
    });
    return () => {
      active = false;
      void stop.then((unlisten) => unlisten()).catch(() => undefined);
    };
  }, [on, openTodos]);
  useTodoQuickAddRunner({
    enabled: on,
    mode,
    page,
    pageMode: notebookProps.pageMode,
    todos,
    scheduledTodos: notebookProps.scheduledTodos,
    onShowToday: notebookProps.onShowToday,
    openEnabledPage,
    collapseIsland,
  });
  todoApi.useProvide(apiHandlers);
  useIslandAction(OPEN_TODOS_ACTION, on ? openTodos : null);
  const date = notebookProps.currentDate;
  const fromRust = todoFileData() !== null;
  useTodoHostEvent("todos.changed", [date, todos, notebookProps.scheduledTodos, activeTodoId], date, fromRust);
  useTodoHostEvent("note.changed", [date, notebookProps.dailyNote], date, fromRust);
  useEffect(() => announceTodosChanged(date), [date, todos, notebookProps.scheduledTodos, activeTodoId, notebookProps.dailyNote]);
  todosIsland.useProvide(useMemo(() => ({ todos, activeTodoId, notebookProps, addTodoOn }), [todos, activeTodoId, notebookProps, addTodoOn]));
  const previewing = useIslandContributed().preview !== null;
  const {
    collapsedTaskTitle: title,
    collapsedTodoCount: count,
    titleAlertStage: alertStage,
    countAlertStage,
  } = useCollapsedTodo(
    on ? todos : NO_TODOS,
    on ? activeTodoId : null,
    on ? settings : { ...settings, showIdleTodoCount: false },
    mode !== "collapsed" || isTucked || !barText || previewing,
    date,
  );
  const line = useMemo(
    () => ({ title, count, alertStage, countAlertStage }),
    [alertStage, count, countAlertStage, title],
  );
  todoLine.useProvide(line);
  const inProgress = useMemo(() => activeTodoId !== null && todos.some((todo) => todo.id === activeTodoId && !todo.completed), [activeTodoId, todos]);
  const ranks = useTextRanks(settings.lyricsIslandPriority);
  const list = todoLineContributions(line, t, ranks);
  if (settings.autoTuckHoldTodo && on && inProgress) list.push({ kind: "hold", reason: "todos.active" });
  if (activeTodoId !== null) list.push({ kind: "hint", key: "todos.active" });
  if (on) {
    const incomplete = todos.filter((todo) => !todo.completed);
    const activeTodo = activeTodoId !== null ? incomplete.find((todo) => todo.id === activeTodoId) ?? null : null;
    const activeSubtask = activeTodo ? activeSubtaskOf(activeTodo) : null;
    const featured = activeTodo ?? incomplete[0] ?? null;
    if (featured) {
      const parentTitle = featured.title.trim();
      list.push({
        kind: "hoverCard",
        id: "todo:summary",
        category: "todo",
        priority: activeTodo ? 55 : 30,
        page: "todo",
        title: activeSubtask?.title || parentTitle || t.island.todoList,
        subtitle: activeTodo
          ? activeSubtask && parentTitle
            ? `${parentTitle} · ${t.island.hoverPreviewCard.todoInProgress(incomplete.length)}`
            : t.island.hoverPreviewCard.todoInProgress(incomplete.length)
          : t.island.hoverPreviewCard.todoRemaining(incomplete.length),
        badge: String(incomplete.length),
      });
    }
  }
  useIslandContributions(OWNER, "todos.island", list);
  return null;
}

runnerSlot.add({ id: "todos.runner", component: TodosRunner }, OWNER);
