import { useCallback, useEffect, useLayoutEffect, useRef, useState, type CSSProperties } from "react";
import { createPortal } from "react-dom";
import { CalendarClock, Clock, Flag, Repeat } from "lucide-react";
import { useTranslation } from "../../../i18n";
import { IslandHoverCard } from "../../../components/IslandHoverCard";
import { RowMenu, type RowMenuGroup } from "../../../components/list/RowMenu";
import { useIslandOverlayDismiss } from "../../../lib/island-overlay/dismissOverlays";
import { getLocalDateString } from "../../../utils/date";
import { placeCalendar } from "../datePicker";
import { parseLeadingTodoTime } from "../leadingTime";
import { TODO_RECURRENCE_KINDS } from "../recurrence";
import { formatRecurrenceSummary, hasTodoTags, TODO_COLORS, TODO_PRIORITIES, todoTagHoverLines, type TodoTags } from "../tags";
import { TodoDateCalendar } from "../TodoDateCalendar";
import { TodoRecurrenceCountPanel } from "./TodoRecurrenceCountPanel";
import { TodoRecurrencePanel } from "./TodoRecurrencePanel";
import { TodoTimePanel } from "./TodoTimePanel";
import type { TodoColor, TodoPriority, TodoRecurrence, TodoRecurrenceKind } from "../types";
import "./TodoTags.css";

type Tagged = {
  title: string;
  priority?: TodoPriority;
  color?: TodoColor;
  recurrence?: TodoRecurrence;
  deadline?: string;
};

type Popover = "date" | "time" | "recurrenceCount" | "recurrenceSchedule";

const ANCHOR_RECURRENCE_KINDS = new Set<TodoRecurrenceKind>(["weekly", "monthly", "yearly", "lunarYearly"]);

type Place = { left: number; top: number; ink: string; fill: string };

const FLAG = { size: 13, strokeWidth: 2, "aria-hidden": true } as const;
const REPEAT = { size: 12, strokeWidth: 2.1, "aria-hidden": true } as const;
const HOVER_PORTAL = ".stage, .side-dock-root, .plugin-window-stage";

function TagMarksSpan({ todo, label }: { todo: Tagged; label?: string }) {
  return (
    <span className="todo-tag-marks" role={label ? "img" : undefined} aria-label={label} aria-hidden={label ? undefined : true}>
      {todo.color && <span className="todo-tag-dot" data-color={todo.color} />}
      {todo.priority && <Flag {...FLAG} className={`todo-tag-flag todo-tag-flag--${todo.priority}`} />}
      {todo.recurrence && (todo.recurrence.remaining !== undefined ? (
        <span className="todo-tag-repeat">
          <Repeat {...REPEAT} />
          <span className="todo-tag-repeat__count">×{todo.recurrence.remaining}</span>
        </span>
      ) : (
        <Repeat {...REPEAT} className="todo-tag-repeat" />
      ))}
    </span>
  );
}

export function TodoTagMarks({ todo }: { todo: Tagged }) {
  const text = useTranslation().todoIsland.tags;
  if (!hasTodoTags(todo)) return null;
  const lines = todoTagHoverLines(todo, text);
  return (
    <IslandHoverCard lines={lines} alignTo=":scope" portalTo={HOVER_PORTAL} anchorClassName="todo-tag-marks-hover">
      <TagMarksSpan todo={todo} label={lines.map((line) => line.text).join(" · ")} />
    </IslandHoverCard>
  );
}

export function TodoTagMenu({ todo, today, onTag }: { todo: Tagged; today?: string; onTag: (tags: TodoTags) => void }) {
  const t = useTranslation();
  const text = t.todoIsland.tags;
  const anchorRef = useRef<HTMLButtonElement>(null);
  const popoverRef = useRef<HTMLDivElement>(null);
  const [menuOpen, setMenuOpen] = useState(false);
  const [popover, setPopover] = useState<Popover | null>(null);
  const [scheduleTarget, setScheduleTarget] = useState<TodoRecurrence | null>(null);
  const [place, setPlace] = useState<Place | null>(null);
  const scheduleDraft = useRef<TodoTags | null>(null);
  const onTagRef = useRef(onTag);
  onTagRef.current = onTag;
  const effectiveToday = today ?? getLocalDateString();
  const tagged = hasTodoTags(todo);
  const leading = parseLeadingTodoTime(todo.title);
  const hoverLines = tagged ? todoTagHoverLines(todo, text) : [];
  const anchorSummary = formatRecurrenceSummary(todo.recurrence, text.recurrenceAnchorSummary);
  const scheduleSummary = anchorSummary ?? leading?.timeKey ?? null;

  useLayoutEffect(() => {
    const anchorEl = anchorRef.current;
    const popoverEl = popoverRef.current;
    if (!popover || !anchorEl || !popoverEl) return;
    const anchor = anchorEl.getBoundingClientRect();
    const island = anchorEl.closest(".island")?.getBoundingClientRect();
    const bounds = {
      left: Math.max(0, island?.left ?? 0),
      top: Math.max(0, island?.top ?? 0),
      right: Math.min(window.innerWidth, island?.right ?? window.innerWidth),
      bottom: Math.min(window.innerHeight, island?.bottom ?? window.innerHeight),
    };
    const style = getComputedStyle(anchorEl);
    setPlace({
      ...placeCalendar(anchor, { width: popoverEl.offsetWidth, height: popoverEl.offsetHeight }, bounds),
      ink: style.getPropertyValue("--island-ink-rgb").trim() || "241, 240, 246",
      fill: style.getPropertyValue("--island-background-color").trim() || "#000",
    });
  }, [popover, scheduleTarget?.kind]);

  const commitScheduleDraft = useCallback(() => {
    const draft = scheduleDraft.current;
    scheduleDraft.current = null;
    if (draft) onTagRef.current(draft);
  }, []);

  useEffect(() => {
    if (!popover) return;
    const close = () => {
      commitScheduleDraft();
      setPopover(null);
      setPlace(null);
    };
    const outside = (event: Event) => {
      const target = event.target;
      if (target instanceof Node && (popoverRef.current?.contains(target) || anchorRef.current?.contains(target))) return;
      close();
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.stopPropagation();
      event.preventDefault();
      close();
    };
    document.addEventListener("pointerdown", outside, true);
    document.addEventListener("scroll", outside, true);
    document.addEventListener("keydown", onKey, true);
    window.addEventListener("blur", close);
    return () => {
      document.removeEventListener("pointerdown", outside, true);
      document.removeEventListener("scroll", outside, true);
      document.removeEventListener("keydown", onKey, true);
      window.removeEventListener("blur", close);
    };
  }, [commitScheduleDraft, popover]);

  const closePopover = () => {
    commitScheduleDraft();
    setPopover(null);
    setPlace(null);
    setScheduleTarget(null);
  };

  useIslandOverlayDismiss(popover !== null, closePopover);

  const groups: RowMenuGroup[] = [
    {
      key: "deadline",
      label: text.groups.deadline,
      items: [
        {
          key: "deadline:pick",
          label: todo.deadline ? text.changeDeadline(todo.deadline.slice(5)) : text.deadline,
          icon: <CalendarClock {...REPEAT} />,
          onSelect: () => setPopover("date"),
        },
        ...(todo.deadline ? [{ key: "deadline:none", label: text.clearDeadline, onSelect: () => onTag({ deadline: undefined }) }] : []),
      ],
    },
    {
      key: "time",
      label: text.groups.time,
      items: [
        {
          key: "time:pick",
          label: leading ? text.changeTime(leading.timeKey) : text.time,
          icon: <Clock {...REPEAT} />,
          onSelect: () => setPopover("time"),
        },
        ...(leading ? [{ key: "time:none", label: text.clearTime, onSelect: () => onTag({ time: undefined }) }] : []),
      ],
    },
    {
      key: "priority",
      label: text.groups.priority,
      selection: "radio",
      items: [
        ...TODO_PRIORITIES.map((priority) => ({
          key: `priority:${priority}`,
          label: text.priority[priority],
          icon: <Flag {...FLAG} className={`todo-tag-flag todo-tag-flag--${priority}`} />,
          selected: todo.priority === priority,
          onSelect: () => onTag({ priority }),
        })),
        ...(todo.priority ? [{ key: "priority:none", label: text.noPriority, role: "menuitem" as const, onSelect: () => onTag({ priority: undefined }) }] : []),
      ],
    },
    {
      key: "color",
      label: text.groups.color,
      selection: "radio",
      items: [
        ...TODO_COLORS.map((color) => ({
          key: `color:${color}`,
          label: text.color[color],
          icon: <span className="todo-tag-dot" data-color={color} aria-hidden="true" />,
          selected: todo.color === color,
          onSelect: () => onTag({ color }),
        })),
        ...(todo.color ? [{ key: "color:none", label: text.noColor, role: "menuitem" as const, onSelect: () => onTag({ color: undefined }) }] : []),
      ],
    },
    {
      key: "recurrence",
      label: text.groups.recurrence,
      selection: "radio",
      items: [
        ...TODO_RECURRENCE_KINDS.map((kind) => ({
          key: `recurrence:${kind}`,
          label: text.recurrence[kind],
          icon: <Repeat {...REPEAT} className="todo-tag-repeat" />,
          selected: todo.recurrence?.kind === kind && (todo.recurrence?.interval ?? 1) === 1,
          onSelect: () => {
            const nextRecurrence: TodoRecurrence = {
              kind,
              ...(todo.recurrence?.remaining !== undefined ? { remaining: todo.recurrence.remaining } : {}),
            };
            onTag({ recurrence: nextRecurrence });
            if (ANCHOR_RECURRENCE_KINDS.has(kind)) {
              setScheduleTarget(nextRecurrence);
              setPopover("recurrenceSchedule");
            }
          },
        })),
        ...(todo.recurrence ? [
          {
            key: "recurrence:schedule",
            label: scheduleSummary ? text.changeRecurrenceSchedule(scheduleSummary) : text.recurrenceSchedule,
            icon: <Repeat {...REPEAT} className="todo-tag-repeat" />,
            role: "menuitem" as const,
            onSelect: () => {
              setScheduleTarget(todo.recurrence ?? null);
              setPopover("recurrenceSchedule");
            },
          },
          {
            key: "recurrence:count",
            label: todo.recurrence.remaining !== undefined ? text.changeRecurrenceCount(todo.recurrence.remaining) : text.recurrenceCount,
            icon: <Repeat {...REPEAT} className="todo-tag-repeat" />,
            role: "menuitem" as const,
            onSelect: () => setPopover("recurrenceCount"),
          },
          { key: "recurrence:none", label: text.noRecurrence, role: "menuitem" as const, onSelect: () => onTag({ recurrence: undefined }) },
        ] : []),
      ],
    },
  ];

  const selectedDate = todo.deadline && todo.deadline >= effectiveToday ? todo.deadline : effectiveToday;
  const activeRecurrence = scheduleTarget ?? todo.recurrence;
  const dialogLabel =
    popover === "time"
      ? text.time
      : popover === "recurrenceCount"
        ? text.recurrenceCount
        : popover === "recurrenceSchedule"
          ? text.recurrenceSchedule
          : text.deadline;
  const menuTrigger = (
    <RowMenu
      label={text.menu(todo.title)}
      tooltip={!tagged}
      onOpenChange={(open) => {
        setMenuOpen(open);
        if (open) closePopover();
      }}
      groups={groups}
      triggerRef={anchorRef}
      buttonClassName={`todo-tag-button${tagged ? " todo-tag-button--set" : ""}`}
    >
      {tagged ? <TagMarksSpan todo={todo} /> : <Flag {...FLAG} className="todo-tag-flag" />}
    </RowMenu>
  );

  return (
    <>
      {tagged ? (
        <IslandHoverCard lines={hoverLines} suppressed={menuOpen || popover !== null} alignTo=":scope" portalTo={HOVER_PORTAL}>
          {menuTrigger}
        </IslandHoverCard>
      ) : (
        menuTrigger
      )}
      {popover && createPortal(
        <div
          ref={popoverRef}
          className="todo-date-calendar"
          role="dialog"
          aria-label={dialogLabel}
          style={{ left: place?.left ?? -9999, top: place?.top ?? -9999, "--todo-cal-ink": place?.ink, "--todo-cal-fill": place?.fill } as CSSProperties}
          onClick={(event) => event.stopPropagation()}
        >
          {popover === "time" ? (
            <TodoTimePanel
              value={leading?.timeKey}
              labels={{ custom: text.customTime, set: text.setTime }}
              onPick={(time) => {
                onTag({ time });
                closePopover();
              }}
            />
          ) : popover === "recurrenceSchedule" && activeRecurrence ? (
            <TodoRecurrencePanel
              key={activeRecurrence.kind}
              recurrence={activeRecurrence}
              time={leading?.timeKey}
              today={effectiveToday}
              onDraft={(next) => {
                scheduleDraft.current = next;
              }}
              onPick={(next) => {
                scheduleDraft.current = null;
                onTag(next);
                closePopover();
              }}
            />
          ) : popover === "recurrenceCount" ? (
            <TodoRecurrenceCountPanel
              value={todo.recurrence?.remaining}
              labels={{ unlimited: text.unlimitedRecurrence, preset: text.recurrenceTimes, custom: text.customRecurrenceCount, set: text.setTime }}
              onPick={(remaining) => {
                if (todo.recurrence) {
                  const next = { ...todo.recurrence };
                  if (remaining !== undefined) next.remaining = remaining;
                  else delete next.remaining;
                  onTag({ recurrence: next });
                }
                closePopover();
              }}
            />
          ) : (
            <TodoDateCalendar
              selected={selectedDate}
              today={effectiveToday}
              labels={{ today: t.todoIsland.today, tomorrow: t.todoIsland.tomorrow }}
              onPick={(date) => {
                onTag({ deadline: date });
                closePopover();
              }}
            />
          )}
        </div>,
        anchorRef.current?.closest(".stage") ?? document.body,
      )}
    </>
  );
}
