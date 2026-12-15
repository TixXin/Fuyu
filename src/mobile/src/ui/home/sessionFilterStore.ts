import { storedChoice } from "../../core/storedChoice.ts";
import { readSessionFilter, type SessionFilter } from "./sessionFilters.ts";

export const SESSION_FILTER_KEY = "fuyu.sessionFilter.v1";

export const sessionFilterStore = storedChoice<SessionFilter>(SESSION_FILTER_KEY, readSessionFilter);
