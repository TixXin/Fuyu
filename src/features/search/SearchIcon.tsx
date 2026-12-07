import {
  AppWindow,
  CalendarDays,
  Calculator,
  ClipboardList,
  File,
  Folder,
  Globe,
  ListTodo,
  Music,
  NotebookPen,
  Search,
  Settings,
  Star,
  Store,
  Terminal,
  WandSparkles,
  Zap,
  type LucideIcon,
} from "lucide-react";

const ICONS: Readonly<Record<string, LucideIcon>> = {
  "app-window": AppWindow,
  file: File,
  folder: Folder,
  terminal: Terminal,
  calculator: Calculator,
  clipboard: ClipboardList,
  "list-todo": ListTodo,
  notebook: NotebookPen,
  globe: Globe,
  search: Search,
  zap: Zap,
  star: Star,
  settings: Settings,
  music: Music,
  calendar: CalendarDays,
  wand: WandSparkles,
  store: Store,
};

export function SearchIcon({ icon, fallback }: { icon?: string | null; fallback?: string | null }) {
  const name = icon ?? fallback ?? "search";
  if (name.startsWith("emoji:")) return <span className="search-icon search-icon--glyph" aria-hidden="true">{name.slice(6)}</span>;
  if (name.startsWith("text:")) return <span className="search-icon search-icon--text" aria-hidden="true">{name.slice(5)}</span>;
  const Icon = ICONS[name] ?? (fallback ? ICONS[fallback] : undefined) ?? Search;
  return <Icon className="search-icon" size={15} strokeWidth={1.8} absoluteStrokeWidth aria-hidden="true" />;
}
