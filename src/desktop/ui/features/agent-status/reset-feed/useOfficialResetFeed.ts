import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { useTranslation } from "../../../i18n";
import { visibilityInterval } from "../../../lib/useVisibilityInterval";
import { sendNoticePush } from "../push/sendPush";
import { useAgentPushSettings } from "../push/useAgentPushSettings";
import { playAgentSound } from "../sounds/player";
import { useAgentSoundSettings } from "../sounds/useAgentSoundSettings";
import { checkOfficialResetFeed, getOfficialResetFeed, type OfficialResetEvent, type ResetFeedSnapshot } from "./api";
import { matchesResetSubscription, officialResetText } from "./model";
import { useOfficialResetSettings } from "./useOfficialResetSettings";

export function useOfficialResetFeed({
  enabled,
  hiddenProviders,
  quiet,
  onEvent,
}: {
  enabled: boolean;
  hiddenProviders: readonly string[];
  quiet: boolean;
  onEvent?: (event: OfficialResetEvent) => void;
}): ResetFeedSnapshot | null {
  const [settings] = useOfficialResetSettings();
  const [push] = useAgentPushSettings();
  const [sounds] = useAgentSoundSettings();
  const text = useTranslation().agent.officialReset;
  const [snapshot, setSnapshot] = useState<ResetFeedSnapshot | null>(null);
  const latest = useRef({ settings, push, sounds, text, hiddenProviders, quiet, onEvent });
  useLayoutEffect(() => {
    latest.current = { settings, push, sounds, text, hiddenProviders, quiet, onEvent };
  });

  const active = enabled && settings.enabled;
  const intervalMs = Math.max(5, settings.intervalMinutes) * 60_000;

  useEffect(() => {
    if (!active) {
      setSnapshot(null);
      return;
    }
    let cancelled = false;
    void getOfficialResetFeed()
      .then((cached) => {
        if (!cancelled) setSnapshot(cached);
      })
      .catch(() => undefined);

    const poll = () => {
      void checkOfficialResetFeed(false)
        .then((result) => {
          if (cancelled) return;
          setSnapshot(result.snapshot);
          const current = latest.current;
          const matched = result.freshEvents.filter((event) =>
            matchesResetSubscription(event, current.settings, current.hiddenProviders),
          );
          if (matched.length === 0) return;
          const newest = matched[0];
          if (!current.quiet) {
            playAgentSound("quotaReset", current.sounds);
          }
          current.onEvent?.(newest);
          if (current.push.enabled && current.push.events.officialReset) {
            for (const item of matched.slice(0, 3)) {
              const formatted = officialResetText(item, current.text);
              sendNoticePush(formatted.title, formatted.body, current.push, {
                immediate: current.settings.pushImmediately,
              }).catch((error: unknown) => console.error("Failed to push official reset notice", error));
            }
          }
        })
        .catch((error: unknown) => console.error("Failed to check official reset feed", error));
    };

    poll();
    const stop = visibilityInterval(poll, intervalMs);
    return () => {
      cancelled = true;
      stop();
    };
  }, [active, intervalMs]);

  return snapshot;
}
