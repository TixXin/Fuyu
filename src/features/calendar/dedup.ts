import type { CalendarEvent } from "./api";
import { SCHEDULED_TODO_UID } from "./todoEvents.ts";

const TIMED_TODO_UID = "todo:";

function normalizeKeyText(value: string | null | undefined): string {
  return typeof value === "string" ? value.trim().replace(/\s+/g, " ").toLowerCase() : "";
}

function isTodoEvent(event: Pick<CalendarEvent, "uid">): boolean {
  return event.uid.startsWith(TIMED_TODO_UID) || event.uid.startsWith(SCHEDULED_TODO_UID);
}

export function eventCalendars(event: Pick<CalendarEvent, "calendar" | "calendars">): string[] {
  const raw = Array.isArray(event.calendars) && event.calendars.length > 0 ? event.calendars : [event.calendar];
  const seen = new Set<string>();
  const out: string[] = [];
  for (const name of raw) {
    if (typeof name !== "string") continue;
    const trimmed = name.trim();
    if (!trimmed || seen.has(trimmed)) continue;
    seen.add(trimmed);
    out.push(trimmed);
  }
  return out;
}

export function duplicateEventKey(event: Pick<CalendarEvent, "uid" | "title" | "startMs" | "endMs" | "allDay">): string | null {
  if (isTodoEvent(event)) return null;
  const title = normalizeKeyText(event.title);
  if (!title) return null;
  return `${title}\0${event.startMs}\0${event.endMs}\0${event.allDay ? 1 : 0}`;
}

function findMatchingIndex(out: readonly CalendarEvent[], bucket: readonly number[], incomingLocation: string): number | undefined {
  for (const index of bucket) {
    if (normalizeKeyText(out[index].location) === incomingLocation) return index;
  }
  if (!incomingLocation) {
    return bucket[0];
  }
  for (const index of bucket) {
    if (!normalizeKeyText(out[index].location)) return index;
  }
  return undefined;
}

function combineEvents(existing: CalendarEvent, incoming: CalendarEvent): CalendarEvent {
  const sources = eventCalendars({
    calendar: existing.calendar,
    calendars: [...eventCalendars(existing), ...eventCalendars(incoming)],
  });
  const existingLocation = existing.location?.trim() ? existing.location : null;
  const incomingLocation = incoming.location?.trim() ? incoming.location : null;
  const merged: CalendarEvent = {
    ...existing,
    calendar: sources[0] ?? existing.calendar,
    location: existingLocation ?? incomingLocation,
    meetingLink: existing.meetingLink || incoming.meetingLink || null,
  };
  if (sources.length > 1) {
    merged.calendars = sources;
  } else {
    delete merged.calendars;
  }
  if (existing.free !== undefined || incoming.free !== undefined) {
    merged.free = existing.free === true && incoming.free === true;
  }
  if (existing.declined !== undefined || incoming.declined !== undefined) {
    merged.declined = existing.declined === true && incoming.declined === true;
  }
  return merged;
}

export function mergeDuplicateEvents(events: readonly CalendarEvent[]): CalendarEvent[] {
  const out: CalendarEvent[] = [];
  const buckets = new Map<string, number[]>();
  for (const event of events) {
    const key = duplicateEventKey(event);
    if (key === null) {
      out.push(event);
      continue;
    }
    const bucket = buckets.get(key);
    if (!bucket) {
      buckets.set(key, [out.length]);
      out.push(event);
      continue;
    }
    const matchIndex = findMatchingIndex(out, bucket, normalizeKeyText(event.location));
    if (matchIndex === undefined) {
      bucket.push(out.length);
      out.push(event);
      continue;
    }
    out[matchIndex] = combineEvents(out[matchIndex], event);
  }
  return out;
}
