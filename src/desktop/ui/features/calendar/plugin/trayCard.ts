import type { CalendarEvent } from "../api";
import { MEETING_LOOKAHEAD_MS, type TrayMeeting } from "../../plugin-kernel/trayRegistry.ts";

export function nextMeeting(events: readonly CalendarEvent[], now: number): TrayMeeting | null {
  let best: CalendarEvent | null = null;
  for (const event of events) {
    if (event.allDay || event.endMs <= now || event.startMs - now > MEETING_LOOKAHEAD_MS) continue;
    if (!best || event.startMs < best.startMs) best = event;
  }
  return best ? { title: best.title, startMs: best.startMs, endMs: best.endMs, link: best.meetingLink } : null;
}
