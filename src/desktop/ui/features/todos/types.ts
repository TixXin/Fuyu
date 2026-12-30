import type { TodoTags } from "./tags";
import type { TodoProject } from "../../lib/todo-projects/prefix";

export type { TodoProject };

export type TodoPriority = "high" | "medium" | "low";
export type TodoColor = "red" | "orange" | "yellow" | "green" | "blue" | "purple";
export type TodoRecurrenceKind = "daily" | "workdays" | "weekly" | "monthly" | "yearly" | "lunarYearly";

export type TodoRecurrence = {
  kind: TodoRecurrenceKind;
  interval?: number;
  remaining?: number;
  weekdays?: number[];
  month?: number;
  monthDay?: number;
};

export type TodoPageMode = "today" | "daily" | "archive" | "review" | "upcoming";

export type TodoSubtask = {
  id: string;
  title: string;
  completed: boolean;
};

export type TodoItem = {
  id: string;
  title: string;
  completed: boolean;
  createdAt: number;
  project?: string;
  startedAt?: number;
  activeSubtaskId?: string;
  priority?: TodoPriority;
  color?: TodoColor;
  recurrence?: TodoRecurrence;
  deadline?: string;
  carriedFrom?: string;
  subtasks?: TodoSubtask[];
  note?: string;
  focusMinutes?: number;
  focusedAt?: number;
  entityId?: string;
  seriesId?: string;
  timeOfDay?: string;
  source?: string;
  externalId?: string;
  updatedAt?: string;
  deviceId?: string;
};

export type ScheduledTodo = {
  id: string;
  title: string;
  date: string;
  createdAt: number;
  project?: string;
  priority?: TodoPriority;
  color?: TodoColor;
  recurrence?: TodoRecurrence;
  deadline?: string;
  carriedFrom?: string;
  subtasks?: TodoSubtask[];
  note?: string;
  seriesId?: string;
  timeOfDay?: string;
  source?: string;
  externalId?: string;
  updatedAt?: string;
  deviceId?: string;
};

export type TodoArchive = {
  date: string;
  todos: TodoItem[];
  dailyNote: string;
  savedAt: number;
  savedToDisk: boolean;
  filePath?: string;
  updatedAt?: string;
};

export type TodoNote = {
  id: string;
  title?: string;
  content: string;
  pinned?: boolean;
  createdAt: number;
  modifiedAt: number;
  dailyDate?: string;
  updatedAt?: string;
  deviceId?: string;
};

export type SaveState = "idle" | "saving" | "saved" | "needs-path" | "error";
export type SavePathState = "idle" | "saved";

export type AddTodoOptions = {
  title?: string;
  note?: string;
  date?: string | null;
  createdAt?: number;
};

export type TodoPageProps = {
  todos: TodoItem[];
  dailyNote: string;
  notes?: TodoNote[];
  draft: string;
  activeTodoId: string | null;
  currentDate: string;
  pageMode: TodoPageMode;
  archives: TodoArchive[];
  selectedArchive: TodoArchive | null;
  saveState: SaveState;
  enableTodoReorder: boolean;
  scrollStartRows: number;
  draftDate: string | null;
  scheduledTodos: ScheduledTodo[];
  onDraftChange: (value: string) => void;
  onDraftDateChange: (date: string | null) => void;
  onAddTodo: (project?: string, options?: AddTodoOptions) => boolean;
  projects: readonly string[];
  pinnedProjects?: readonly string[];
  defaultProject?: string;
  canCreateProject: boolean;
  onCreateProject: (name: string) => string | undefined;
  onRenameProject?: (oldName: string, newName: string) => string | undefined;
  onTogglePinProject?: (name: string) => void;
  onReorderProject?: (sourceName: string, targetName: string) => void;
  onShowUpcoming: () => void;
  onDeleteScheduledTodo: (id: string) => void;
  onTagScheduledTodo: (id: string, tags: TodoTags) => void;
  onToggleTodo: (id: string) => void;
  onUpdateTodo: (id: string, title: string, from?: string) => void;
  onTagTodo: (id: string, tags: TodoTags) => void;
  onStartTodo: (id: string) => void;
  onDeleteTodo: (id: string) => void;
  onReorderTodo: (sourceId: string, targetId: string) => void;
  onMoveTodoProject?: (todoId: string, project: string | undefined) => void;
  onAddSubtask?: (todoId: string, title: string) => void;
  onStartSubtask?: (todoId: string, subtaskId: string) => void;
  onToggleSubtask?: (todoId: string, subtaskId: string) => void;
  onDeleteSubtask?: (todoId: string, subtaskId: string) => void;
  onUpdateTodoNote?: (todoId: string, note: string, from?: string) => void;
  onSaveToday: () => void;
  onShowArchive: () => void;
  onShowDaily: () => void;
  onShowToday: () => void;
  onDailyNoteChange: (value: string) => void;
  onRemoveDailyNoteImage?: (path: string) => void;
  onCreateNote?: (content?: string) => TodoNote;
  onUpdateNote?: (id: string, content: string) => void;
  onUpdateNoteTitle?: (id: string, title: string) => void;
  onTogglePinNote?: (id: string) => void;
  onDeleteNote?: (id: string) => void;
  onRemoveNoteImage?: (id: string, path: string) => void;
  onSelectArchive: (date: string) => void;
};
