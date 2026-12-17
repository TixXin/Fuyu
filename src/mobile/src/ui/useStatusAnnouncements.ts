import { useEffect, useRef, useSyncExternalStore } from "react";
import { AccessibilityInfo, AppState } from "react-native";
import { sendQueue } from "../core/sendQueue.ts";
import { useConnection } from "../core/useConnection.ts";
import { outboxProblemKey } from "./session/failureText.ts";
import { useText } from "../i18n/useText.ts";
import {
  createAnnouncementDeduper,
  createApprovalTracker,
  createConnectionTracker,
  createSendFailureTracker,
  type ApprovalBrief,
} from "./a11yAnnouncements.ts";

const shouldSpeak = createAnnouncementDeduper();

export function announcePolite(message: string): void {
  if (!shouldSpeak(message)) return;
  AccessibilityInfo.announceForAccessibility(message);
}

export function useStatusAnnouncements(): void {
  const t = useText();
  const snap = useConnection();
  const outbox = useSyncExternalStore(sendQueue.subscribe, sendQueue.entries, sendQueue.entries);
  const connTracker = useRef(createConnectionTracker()).current;
  const sendTracker = useRef(createSendFailureTracker()).current;
  const activeRef = useRef(AppState.currentState === "active");

  useEffect(() => {
    const sub = AppState.addEventListener("change", (next) => {
      activeRef.current = next === "active";
    });
    return () => sub.remove();
  }, []);

  useEffect(() => {
    const events = connTracker.update({
      loaded: snap.loaded,
      demo: snap.demo,
      active: activeRef.current,
      computers: snap.computers.map((item) => ({
        id: item.id,
        name: item.paired.desktop.name || t("settingsComputer"),
        state: item.state,
      })),
    });
    for (const event of events) {
      if (event.kind === "connected") announcePolite(t("a11yConnected", { name: event.name }));
      else if (event.kind === "disconnected") announcePolite(t("a11yDisconnected", { name: event.name }));
    }
  }, [snap.loaded, snap.demo, snap.computers, connTracker, t]);

  useEffect(() => {
    const event = sendTracker.update(outbox);
    if (!event || event.kind !== "sendFailed") return;
    const entry = outbox.find((item) => item.id === event.entryId);
    if (entry?.problemCode) announcePolite(t("a11ySendFailed", { reason: t(outboxProblemKey(entry)) }));
    else announcePolite(t("a11ySendFailedPlain"));
  }, [outbox, sendTracker, t]);
}

export function useApprovalAnnouncements(ready: boolean, known: boolean, approvals: readonly ApprovalBrief[]): void {
  const t = useText();
  const tracker = useRef(createApprovalTracker()).current;

  useEffect(() => {
    const event = tracker.update(ready, known, approvals);
    if (!event || event.kind !== "approvals") return;
    if (event.count === 1 && event.toolName) announcePolite(t("a11yApprovalArrivedOne", { tool: event.toolName }));
    else announcePolite(t("a11yApprovalArrivedMany", { count: event.count }));
  }, [ready, known, approvals, tracker, t]);
}
