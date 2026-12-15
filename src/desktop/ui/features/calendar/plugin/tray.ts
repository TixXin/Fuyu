import { getCalendarEvents, openMeetingLink } from "../api";
import { prepareCalendarEvents } from "../calendarPrefs";
import { loadCalendarPrefs } from "../storage";
import { registerTrayMeetingProvider } from "../../plugin-kernel/trayRegistry";
import { nextMeeting } from "./trayCard";

registerTrayMeetingProvider({
  read: async (now) => {
    const calendar = await getCalendarEvents();
    return nextMeeting(prepareCalendarEvents(calendar.events, loadCalendarPrefs()), now);
  },
  join: async (link) => {
    await openMeetingLink(link);
  },
});
