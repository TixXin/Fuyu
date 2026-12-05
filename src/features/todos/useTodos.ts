import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { defaultProjectName, planNewTodoAddition } from "./newTodoDefaults.ts";
import { noteImagePaths, removeNoteImageTag, unreferencedNoteImages } from "./noteImages.ts";
import { updateTodoNote as applyTodoNoteUpdate } from "./normalize.ts";
import { MAX_TODO_PROJECTS, readProject } from "./project.ts";
import { hasPendingRecurringSchedule, nextOccurrenceDate, recurrencesLeftBehind } from "./recurrence.ts";
import { loadCurrentTodoDate, loadDailyNote, saveCurrentTodoDate, saveDailyNote } from "./storage.ts";
import { subscribeTodoCompletions } from "./todoStore.ts";
import { filterArchivesByRetention } from "./todoPrefs.ts";
import type { AddTodoOptions, TodoItem, TodoPageMode, TodoProject } from "./types.ts";
import { useHolidayMarks } from "./useHolidayMarks";
import { useScheduledTodos } from "./useScheduledTodos";
import { useTodoApiHandlers } from "./useTodoApiHandlers";
import { useTodoArchives } from "./useTodoArchives";
import { useTodoDayReminders } from "./useTodoDayReminders";
import { useTodoFileField } from "./useTodoFileField";
import { useTodoFocusTimer, type FocusCreditKind } from "./useTodoFocusTimer";
import { discardTodoImages } from "./useTodoImageUpload";
import { useTodoList } from "./useTodoList";
import { useTodoPrefs } from "./useTodoPrefs";
import { useTodoProjectSync } from "./useTodoProjectSync";
import { useTodoRollover } from "./useTodoRollover";
import { useTodoSaving } from "./useTodoSaving";

type TodosOptions = {
  carryOverIncompleteTodos: boolean;
  projects: readonly TodoProject[];
  onProjectsChange: (projects: TodoProject[]) => void;
  onStartTodo: () => void;
  onMissingSaveDirectory: () => void;
};

export function useTodos({
  carryOverIncompleteTodos,
  projects,
  onProjectsChange,
  onStartTodo,
  onMissingSaveDirectory,
}: TodosOptions) {
  const [prefs] = useTodoPrefs();
  const holidayMarks = useHolidayMarks();
  const focusDoneRef = useRef<(todoId: string, minutes: number, kind: FocusCreditKind) => void>(() => undefined);
  const completedRef = useRef<(todo: TodoItem) => void>(() => undefined);
  const focusTimer = useTodoFocusTimer({
    enabled: prefs.focusTimerEnabled,
    focusMinutes: prefs.focusTimerMinutes,
    onFocusCompleted: (todoId, minutes, kind) => focusDoneRef.current(todoId, minutes, kind),
  });
  const list = useTodoList(onStartTodo, {
    completionSound: prefs.completionSound,
    insertPosition: prefs.insertPosition,
    autoCompleteFromSubtasks: prefs.autoCompleteFromSubtasks,
    onTodoStarted: focusTimer.start,
    onTodoStopped: focusTimer.stop,
    onTodoCompleted: (todo) => completedRef.current(todo),
  });
  focusDoneRef.current = list.addFocusMinutes;
  const { todos, setTodos, draftTodo, setDraftTodo, activeTodoId, stopAllTodos, insertItem } = list;
  const [dailyNote, setDailyNote] = useState(loadDailyNote);
  useTodoFileField("dailyNote", setDailyNote);
  const [currentTodoDate, setCurrentTodoDate] = useState<string>(() => loadCurrentTodoDate(prefs.dayStartHour));
  useTodoDayReminders(prefs, currentTodoDate, todos);
  const { archives, setArchives, upsertArchive } = useTodoArchives(prefs.archiveRetentionDays);
  const visibleArchives = useMemo(
    () => filterArchivesByRetention(archives, currentTodoDate, prefs.archiveRetentionDays),
    [archives, currentTodoDate, prefs.archiveRetentionDays],
  );
  const { scheduledTodos, setScheduledTodos, scheduleTodo, deleteScheduledTodo: removeScheduledItem, tagScheduledTodo } =
    useScheduledTodos(currentTodoDate, setTodos, prefs.dayStartHour, prefs.dueReminderScope);
  const latestSourcesRef = useRef({ todos, scheduled: scheduledTodos, dailyNote, archives });
  latestSourcesRef.current = { todos, scheduled: scheduledTodos, dailyNote, archives };

  completedRef.current = (todo: TodoItem) => {
    if (!todo.recurrence) return;
    if (hasPendingRecurringSchedule(scheduledTodos, todo.title, todo.project, todo.recurrence, currentTodoDate)) return;
    const nextDate = nextOccurrenceDate(currentTodoDate, todo.recurrence, prefs.recurrenceHolidayAware ? holidayMarks : undefined);
    if (nextDate > currentTodoDate) {
      scheduleTodo(todo.title, nextDate, todo.project, {
        priority: todo.priority,
        color: todo.color,
        recurrence: todo.recurrence,
      });
    }
  };
  const editProjects = useTodoProjectSync({
    projects, onProjectsChange, currentDate: currentTodoDate, todos, setTodos, scheduledTodos, setScheduledTodos, archives, setArchives,
  });
  const projectNames = useMemo(() => projects.map((project) => project.name), [projects]);
  const defaultProject = useMemo(() => defaultProjectName(prefs.defaultProject, projects), [prefs.defaultProject, projects]);
  const createProject = useCallback((value: string) => {
    const name = readProject(value);
    if (!name) return undefined;
    if (projects.some((project) => project.name === name)) return name;
    return editProjects({ type: "add", name }) ? name : undefined;
  }, [editProjects, projects]);
  const onApiTodoCompleted = useCallback((todo: TodoItem) => completedRef.current(todo), []);
  useEffect(() => subscribeTodoCompletions(onApiTodoCompleted), [onApiTodoCompleted]);
  const apiHandlers = useTodoApiHandlers({
    date: currentTodoDate, todos, scheduledTodos, activeTodoId, dailyNote, archives,
    setTodos, setDailyNote, scheduleTodo, onTodoCompleted: onApiTodoCompleted,
  });
  const [draftDate, setDraftDate] = useState<string | null>(null);

  const commitPlannedTodo = useCallback(
    (plan: NonNullable<ReturnType<typeof planNewTodoAddition>>) => {
      if (plan.kind === "schedule") {
        scheduleTodo(plan.title, plan.date, plan.project, plan.tags, {
          ...(plan.note ? { note: plan.note } : {}),
          ...(plan.createdAt !== undefined ? { createdAt: plan.createdAt } : {}),
        });
      } else {
        insertItem(plan.title, plan.project, plan.priority, plan.recurrence, {
          ...(plan.note ? { note: plan.note } : {}),
          ...(plan.createdAt !== undefined ? { createdAt: plan.createdAt } : {}),
        });
      }
    },
    [insertItem, scheduleTodo],
  );

  const addTodo = useCallback((defaultProjectArg?: string, options?: AddTodoOptions) => {
    const plan = planNewTodoAddition({
      rawTitle: options?.title ?? draftTodo,
      defaultProject: typeof defaultProjectArg === "string" ? defaultProjectArg : undefined,
      targetDateInput: options?.date !== undefined ? options.date : draftDate,
      currentTodoDate,
      inlineSyntax: prefs.inlineSyntax,
      defaultPriority: prefs.defaultPriority,
      note: options?.note,
      createdAt: options?.createdAt,
    });
    if (!plan) return;
    commitPlannedTodo(plan);
    if (options?.title === undefined) {
      setDraftTodo("");
    }
    setDraftDate(null);
  }, [commitPlannedTodo, currentTodoDate, draftDate, draftTodo, prefs.defaultPriority, prefs.inlineSyntax, setDraftTodo]);

  const addTodoOn = useCallback((rawTitle: string, date: string, note?: string) => {
    const plan = planNewTodoAddition({
      rawTitle,
      defaultProject,
      targetDateInput: date,
      currentTodoDate,
      inlineSyntax: prefs.inlineSyntax,
      defaultPriority: prefs.defaultPriority,
      note,
    });
    if (!plan) return;
    commitPlannedTodo(plan);
  }, [commitPlannedTodo, currentTodoDate, defaultProject, prefs.defaultPriority, prefs.inlineSyntax]);

  const deleteTodo = useCallback((id: string) => {
    const current = latestSourcesRef.current;
    const target = current.todos.find((todo) => todo.id === id);
    const nextTodos = current.todos.filter((todo) => todo.id !== id);
    latestSourcesRef.current = { ...current, todos: nextTodos };
    list.deleteTodo(id);
    if (target?.note) {
      const orphans = unreferencedNoteImages(noteImagePaths(target.note), latestSourcesRef.current);
      if (orphans.length > 0) discardTodoImages(orphans);
    }
  }, [list]);

  const deleteScheduledTodo = useCallback((id: string) => {
    const current = latestSourcesRef.current;
    const target = current.scheduled.find((todo) => todo.id === id);
    const nextScheduled = current.scheduled.filter((todo) => todo.id !== id);
    latestSourcesRef.current = { ...current, scheduled: nextScheduled };
    removeScheduledItem(id);
    if (target?.note) {
      const orphans = unreferencedNoteImages(noteImagePaths(target.note), latestSourcesRef.current);
      if (orphans.length > 0) discardTodoImages(orphans);
    }
  }, [removeScheduledItem]);

  const updateTodoNote = useCallback((todoId: string, nextNote: string) => {
    const current = latestSourcesRef.current;
    const target = current.todos.find((todo) => todo.id === todoId);
    const oldPaths = noteImagePaths(target?.note);
    const nextTodos = current.todos.map((todo) => (todo.id === todoId ? applyTodoNoteUpdate(todo, nextNote) : todo));
    latestSourcesRef.current = { ...current, todos: nextTodos };
    list.updateNote(todoId, nextNote);
    if (oldPaths.length > 0) {
      const updated = nextTodos.find((todo) => todo.id === todoId);
      const nextSet = new Set(noteImagePaths(updated?.note));
      const removed = oldPaths.filter((path) => !nextSet.has(path));
      const orphans = unreferencedNoteImages(removed, latestSourcesRef.current);
      if (orphans.length > 0) discardTodoImages(orphans);
    }
  }, [list]);

  const updateDailyNote = useCallback((nextDailyNote: string) => {
    latestSourcesRef.current = { ...latestSourcesRef.current, dailyNote: nextDailyNote };
    setDailyNote(nextDailyNote);
  }, []);

  const removeDailyNoteImage = useCallback((targetPath: string) => {
    const current = latestSourcesRef.current;
    const nextDailyNote = removeNoteImageTag(current.dailyNote, targetPath);
    const nextSources = { ...current, dailyNote: nextDailyNote };
    latestSourcesRef.current = nextSources;
    setDailyNote(nextDailyNote);
    const orphans = unreferencedNoteImages([targetPath], nextSources);
    if (orphans.length > 0) discardTodoImages(orphans);
  }, []);

  const [todoPageMode, setTodoPageMode] = useState<TodoPageMode>("today");
  const [selectedArchiveDate, setSelectedArchiveDate] = useState<string | null>(null);
  const selectedArchive = visibleArchives.find((archive) => archive.date === selectedArchiveDate) ?? null;
  const { saveDirectory, saveState, markdownOptions, saveTodosToDisk, saveTodayTodos } = useTodoSaving({
    currentTodoDate,
    todos,
    dailyNote,
    prefs,
    upsertArchive,
    onMissingSaveDirectory,
  });

  const openMode = useCallback((mode: TodoPageMode, clearDraft = true) => {
    setTodoPageMode(mode);
    setSelectedArchiveDate(null);
    if (clearDraft) setDraftTodo("");
  }, [setDraftTodo]);

  const selectArchive = useCallback((date: string) => {
    if (date === currentTodoDate) {
      openMode("today");
      return;
    }
    setSelectedArchiveDate(date);
    setTodoPageMode("review");
    setDraftTodo("");
  }, [currentTodoDate, openMode, setDraftTodo]);

  const startDay = useCallback((nextDate: string, carriedTodos: TodoItem[]) => {
    if (!carryOverIncompleteTodos) {
      const marks = prefs.recurrenceHolidayAware ? holidayMarks : undefined;
      for (const plan of recurrencesLeftBehind(todos, scheduledTodos, currentTodoDate, marks)) {
        scheduleTodo(plan.title, plan.date, plan.project, plan.tags);
      }
    }
    setTodos(carriedTodos);
    stopAllTodos();
    setDailyNote(prefs.noteTemplate);
    setCurrentTodoDate(nextDate);
    setTodoPageMode("today");
    setSelectedArchiveDate(null);
  }, [carryOverIncompleteTodos, currentTodoDate, holidayMarks, prefs.noteTemplate, prefs.recurrenceHolidayAware, scheduleTodo, scheduledTodos, setTodos, stopAllTodos, todos]);

  useTodoRollover({
    currentTodoDate,
    dayStartHour: prefs.dayStartHour,
    markdownOptions,
    noteTemplate: prefs.noteTemplate,
    todos,
    dailyNote,
    carryOverIncompleteTodos,
    saveDirectory,
    saveTodosToDisk,
    upsertArchive,
    onStartDay: startDay,
  });

  const showUpcoming = useCallback(() => openMode("upcoming", false), [openMode]);
  const showArchive = useCallback(() => openMode("archive"), [openMode]);
  const showDaily = useCallback(() => openMode("daily"), [openMode]);
  const showToday = useCallback(() => openMode("today"), [openMode]);

  useEffect(() => { saveDailyNote(dailyNote); }, [dailyNote]);
  useEffect(() => { saveCurrentTodoDate(currentTodoDate); }, [currentTodoDate]);

  return {
    todos,
    activeTodoId,
    apiHandlers,
    addTodoOn,
    notebookProps: {
      todos,
      dailyNote,
      draft: draftTodo,
      activeTodoId,
      currentDate: currentTodoDate,
      pageMode: todoPageMode,
      archives: visibleArchives,
      selectedArchive,
      saveState,
      draftDate,
      scheduledTodos,
      onDraftChange: setDraftTodo,
      onDraftDateChange: setDraftDate,
      onAddTodo: addTodo,
      projects: projectNames,
      defaultProject,
      canCreateProject: projects.length < MAX_TODO_PROJECTS,
      onCreateProject: createProject,
      onShowUpcoming: showUpcoming,
      onDeleteScheduledTodo: deleteScheduledTodo,
      onTagScheduledTodo: tagScheduledTodo,
      onToggleTodo: list.toggleTodo,
      onUpdateTodo: list.updateTodoTitle,
      onTagTodo: list.tagTodo,
      onStartTodo: list.startTodo,
      onDeleteTodo: deleteTodo,
      onReorderTodo: list.reorderTodo,
      onAddSubtask: list.addSubtask,
      onToggleSubtask: list.toggleSubtask,
      onDeleteSubtask: list.deleteSubtask,
      onUpdateTodoNote: updateTodoNote,
      onSaveToday: saveTodayTodos,
      onShowArchive: showArchive,
      onShowDaily: showDaily,
      onShowToday: showToday,
      onDailyNoteChange: updateDailyNote,
      onRemoveDailyNoteImage: removeDailyNoteImage,
      onSelectArchive: selectArchive,
    },
  };
}
