import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { rescheduleTaggedTodo } from "./anchorMove.ts";
import { setTodoHolidayMarks } from "./api";
import type { TodoGameQuietSettings } from "./gameQuiet.ts";
import { defaultProjectName, planNewTodoAddition } from "./newTodoDefaults.ts";
import { removeNoteImageTag } from "./noteImages.ts";
import { MAX_TODO_PROJECTS, readProject, sortTodoProjects } from "./project.ts";
import { planNextOccurrence, recurrencesLeftBehind } from "./recurrence.ts";
import { sortScheduledTodos } from "./schedule.ts";
import { loadCurrentTodoDate, loadDailyNote, saveCurrentTodoDate, saveDailyNote } from "./storage.ts";
import type { TodoTags } from "./tags.ts";
import { filterArchivesByRetention } from "./todoPrefs.ts";
import { canRolloverTodoFile, subscribeTodoCompletions } from "./todoStore.ts";
import type { AddTodoOptions, ScheduledTodo, TodoItem, TodoPageMode, TodoProject } from "./types.ts";
import { useHolidayMarks } from "./useHolidayMarks";
import { useScheduledTodos } from "./useScheduledTodos";
import { useTodoApiHandlers } from "./useTodoApiHandlers";
import { useTodoArchives } from "./useTodoArchives";
import { useTodoDayReminders } from "./useTodoDayReminders";
import { useTodoFileField } from "./useTodoFileField";
import { useTodoFocusTimer, type FocusCreditKind } from "./useTodoFocusTimer";
import { discardUnreferencedTodoImages, useTodoImageCleanup } from "./useTodoImageCleanup";
import { useTodoList } from "./useTodoList";
import { useTodoNotes } from "./useTodoNotes";
import { useTodoPrefs } from "./useTodoPrefs";
import { useTodoProjectSync } from "./useTodoProjectSync";
import { useTodoRollover } from "./useTodoRollover";
import { useTodoSaving } from "./useTodoSaving";

type TodosOptions = {
  carryOverIncompleteTodos: boolean;
  remindersEnabled?: boolean;
  gameQuiet?: TodoGameQuietSettings;
  projects: readonly TodoProject[];
  onProjectsChange: (projects: TodoProject[]) => void;
  onStartTodo: () => void;
  onMissingSaveDirectory: () => void;
};

export function useTodos({
  carryOverIncompleteTodos,
  remindersEnabled = true,
  gameQuiet,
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
  const { todos, setTodos, draftTodo, setDraftTodo, activeTodoId, stopAllTodos, insertItem, tagTodo: tagListTodo } = list;
  const [dailyNote, setDailyNote] = useState(loadDailyNote);
  useTodoFileField("dailyNote", setDailyNote);
  const [currentTodoDate, setCurrentTodoDate] = useState<string>(() => loadCurrentTodoDate(prefs.dayStartHour));
  useTodoFileField("date", setCurrentTodoDate);
  useTodoDayReminders(prefs, currentTodoDate, todos, list.completeTodo, { enabled: remindersEnabled, gameQuiet });
  const { archives, setArchives, upsertArchive, refreshArchive } = useTodoArchives(prefs.archiveRetentionDays);
  const visibleArchives = useMemo(
    () => filterArchivesByRetention(archives, currentTodoDate, prefs.archiveRetentionDays),
    [archives, currentTodoDate, prefs.archiveRetentionDays],
  );
  const { scheduledTodos, setScheduledTodos, scheduleTodo, deleteScheduledTodo, tagScheduledTodo, notifyDueTodos } =
    useScheduledTodos(currentTodoDate, setTodos, prefs.dayStartHour, prefs.dueReminderScope);
  const latestSourcesRef = useRef({ todos, scheduled: scheduledTodos, dailyNote, notes: [] as ReturnType<typeof useTodoNotes>["notes"], archives });
  const { notes, createNote, updateNote, updateNoteTitle, togglePinNote, deleteNote, removeNoteImage, syncDailyNote } = useTodoNotes({
    dailyNote,
    currentDate: currentTodoDate,
    archives,
    noteTemplate: prefs.noteTemplate,
    latestSourcesRef,
    onDailyNoteProjected: setDailyNote,
  });
  latestSourcesRef.current = { todos, scheduled: scheduledTodos, dailyNote, notes, archives };
  useTodoImageCleanup(latestSourcesRef.current);

  const holidaySyncSignatureRef = useRef<string | null>(null);
  useEffect(() => {
    if (!canRolloverTodoFile()) return;
    const record: Record<string, "off" | "work"> = {};
    for (const [day, mark] of holidayMarks.entries()) record[day] = mark;
    const signature = `${prefs.recurrenceHolidayAware ? "1" : "0"}:${JSON.stringify(record)}`;
    if (holidaySyncSignatureRef.current === signature) return;
    holidaySyncSignatureRef.current = signature;
    void setTodoHolidayMarks(record, prefs.recurrenceHolidayAware).catch(() => undefined);
  }, [holidayMarks, prefs.recurrenceHolidayAware]);

  completedRef.current = (todo: TodoItem) => {
    if (canRolloverTodoFile()) return;
    const marks = prefs.recurrenceHolidayAware ? holidayMarks : undefined;
    const plan = planNextOccurrence(todo, latestSourcesRef.current.scheduled, currentTodoDate, marks);
    if (plan) {
      const created = scheduleTodo(plan.title, plan.date, plan.project, plan.tags, {
        ...(plan.seriesId ? { seriesId: plan.seriesId } : {}),
        ...(plan.timeOfDay ? { timeOfDay: plan.timeOfDay } : {}),
      });
      latestSourcesRef.current = {
        ...latestSourcesRef.current,
        scheduled: [...latestSourcesRef.current.scheduled, created],
      };
    }
  };
  const editProjects = useTodoProjectSync({
    projects, onProjectsChange, currentDate: currentTodoDate, todos, setTodos, scheduledTodos, setScheduledTodos, archives, setArchives,
  });
  const orderedProjects = useMemo(() => sortTodoProjects(projects), [projects]);
  const projectNames = useMemo(() => orderedProjects.map((project) => project.name), [orderedProjects]);
  const pinnedProjects = useMemo(() => orderedProjects.filter((project) => project.pinned).map((project) => project.name), [orderedProjects]);
  const defaultProject = useMemo(() => defaultProjectName(prefs.defaultProject, orderedProjects), [prefs.defaultProject, orderedProjects]);
  const createProject = useCallback((value: string) => {
    const name = readProject(value);
    if (!name) return undefined;
    if (projects.some((project) => project.name === name)) return name;
    return editProjects({ type: "add", name }) ? name : undefined;
  }, [editProjects, projects]);
  const togglePinProject = useCallback((name: string) => {
    const found = projects.find((project) => project.name === name);
    if (found) editProjects({ type: "togglePin", id: found.id });
  }, [editProjects, projects]);
  const reorderProject = useCallback((sourceName: string, targetName: string) => {
    editProjects({ type: "reorder", sourceName, targetName });
  }, [editProjects]);
  const tagTodo = useCallback((id: string, tags: TodoTags) => {
    const target = latestSourcesRef.current.todos.find((todo) => todo.id === id);
    const moved = target ? rescheduleTaggedTodo(target, tags, currentTodoDate) : null;
    if (!moved) {
      tagListTodo(id, tags);
      return;
    }
    setTodos((current) => current.filter((todo) => todo.id !== id));
    setScheduledTodos((current) => sortScheduledTodos([...current.filter((todo) => todo.id !== id), moved]));
  }, [currentTodoDate, setScheduledTodos, setTodos, tagListTodo]);
  const onApiTodoCompleted = useCallback((todo: TodoItem) => completedRef.current(todo), []);
  useEffect(() => subscribeTodoCompletions(onApiTodoCompleted), [onApiTodoCompleted]);
  const apiHandlers = useTodoApiHandlers({
    date: currentTodoDate, todos, scheduledTodos, activeTodoId, dailyNote, archives,
    setTodos, setScheduledTodos, setDailyNote, scheduleTodo, onTodoCompleted: onApiTodoCompleted,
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
    if (!plan) return false;
    commitPlannedTodo(plan);
    if (options?.title === undefined) {
      setDraftTodo("");
    }
    setDraftDate(null);
    return true;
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
    if (!plan) return false;
    commitPlannedTodo(plan);
    return true;
  }, [commitPlannedTodo, currentTodoDate, defaultProject, prefs.defaultPriority, prefs.inlineSyntax]);

  const updateDailyNote = useCallback((nextDailyNote: string) => {
    latestSourcesRef.current = { ...latestSourcesRef.current, dailyNote: nextDailyNote };
    setDailyNote(nextDailyNote);
    syncDailyNote(nextDailyNote);
  }, [syncDailyNote]);

  const removeDailyNoteImage = useCallback((targetPath: string) => {
    const nextDailyNote = removeNoteImageTag(latestSourcesRef.current.dailyNote, targetPath);
    latestSourcesRef.current = { ...latestSourcesRef.current, dailyNote: nextDailyNote };
    setDailyNote(nextDailyNote);
    syncDailyNote(nextDailyNote);
    discardUnreferencedTodoImages([targetPath], latestSourcesRef.current);
  }, [syncDailyNote]);

  const [todoPageMode, setTodoPageMode] = useState<TodoPageMode>("today");
  const [selectedArchiveDate, setSelectedArchiveDate] = useState<string | null>(null);
  const selectedArchive = visibleArchives.find((archive) => archive.date === selectedArchiveDate) ?? null;
  const { saveDirectory, saveState, markdownOptions, saveTodosToDisk, saveTodayTodos } = useTodoSaving({
    currentTodoDate,
    todos,
    dailyNote,
    prefs,
    upsertArchive,
    refreshArchive,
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
        scheduleTodo(plan.title, plan.date, plan.project, plan.tags, {
          ...(plan.seriesId ? { seriesId: plan.seriesId } : {}),
          ...(plan.timeOfDay ? { timeOfDay: plan.timeOfDay } : {}),
        });
      }
    }
    setTodos(carriedTodos);
    stopAllTodos();
    setDailyNote(prefs.noteTemplate);
    setCurrentTodoDate(nextDate);
    setTodoPageMode("today");
    setSelectedArchiveDate(null);
  }, [carryOverIncompleteTodos, currentTodoDate, holidayMarks, prefs.noteTemplate, prefs.recurrenceHolidayAware, scheduleTodo, scheduledTodos, setTodos, stopAllTodos, todos]);

  const onAtomicRollover = useCallback((promotedDue: ScheduledTodo[]) => {
    stopAllTodos();
    notifyDueTodos(promotedDue);
    setTodoPageMode("today");
    setSelectedArchiveDate(null);
  }, [notifyDueTodos, stopAllTodos]);

  useTodoRollover({
    currentTodoDate,
    dayStartHour: prefs.dayStartHour,
    archiveRetentionDays: prefs.archiveRetentionDays,
    recurrenceHolidayAware: prefs.recurrenceHolidayAware,
    markdownOptions,
    noteTemplate: prefs.noteTemplate,
    todos,
    dailyNote,
    carryOverIncompleteTodos,
    saveDirectory,
    saveTodosToDisk,
    upsertArchive,
    refreshArchive,
    onStartDay: startDay,
    onAtomicRollover,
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
      notes,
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
      pinnedProjects,
      defaultProject,
      canCreateProject: projects.length < MAX_TODO_PROJECTS,
      onCreateProject: createProject,
      onTogglePinProject: togglePinProject,
      onReorderProject: reorderProject,
      onShowUpcoming: showUpcoming,
      onDeleteScheduledTodo: deleteScheduledTodo,
      onTagScheduledTodo: tagScheduledTodo,
      onToggleTodo: list.toggleTodo,
      onUpdateTodo: list.updateTodoTitle,
      onTagTodo: tagTodo,
      onStartTodo: list.startTodo,
      onDeleteTodo: list.deleteTodo,
      onReorderTodo: list.reorderTodo,
      onMoveTodoProject: list.moveTodoProject,
      onAddSubtask: list.addSubtask,
      onStartSubtask: list.startSubtask,
      onToggleSubtask: list.toggleSubtask,
      onDeleteSubtask: list.deleteSubtask,
      onUpdateTodoNote: list.updateNote,
      onSaveToday: saveTodayTodos,
      onShowArchive: showArchive,
      onShowDaily: showDaily,
      onShowToday: showToday,
      onDailyNoteChange: updateDailyNote,
      onRemoveDailyNoteImage: removeDailyNoteImage,
      onCreateNote: createNote,
      onUpdateNote: updateNote,
      onUpdateNoteTitle: updateNoteTitle,
      onTogglePinNote: togglePinNote,
      onDeleteNote: deleteNote,
      onRemoveNoteImage: removeNoteImage,
      onSelectArchive: selectArchive,
    },
  };
}
