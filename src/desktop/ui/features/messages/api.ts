import { listenIslandEntry, openIslandEntry } from "../../lib/island-entry/api.ts";

export const MESSAGE_SAMPLE_REQUESTED_EVENT = "message-sample-requested";

export function requestMessageSample() {
  return openIslandEntry(MESSAGE_SAMPLE_REQUESTED_EVENT);
}

export function listenMessageSampleRequested(handler: () => void) {
  return listenIslandEntry(MESSAGE_SAMPLE_REQUESTED_EVENT, () => handler());
}
