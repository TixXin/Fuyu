import { router } from "expo-router";
import { useCallback, type ReactNode } from "react";
import { connection } from "../../core/connection.ts";
import { useText } from "../../i18n/useText.ts";
import { announcePolite } from "../useStatusAnnouncements.ts";
import { Composer } from "./Composer.tsx";
import { replyNotice } from "./desktopReply.ts";
import { ReplyBlockedCard } from "./ReplyBlockedCard.tsx";
import { resolveReplyAvailability, type ReplyActionKind } from "./replyState.ts";
import type { SessionCaps } from "./useReplyCapabilities.ts";

type Props = {
  desktopId: string | null;
  online: boolean;
  demo: boolean;
  working: boolean;
  stopOutdated: boolean;
  agent: string;
  sessionKey: string;
  caps: SessionCaps | null;
  capsError: string | null;
  capsChecking: boolean;
  about: { methods?: string[] } | null;
  accessory: ReactNode;
  onRecheck: () => Promise<void>;
  onStop?: () => Promise<string | null>;
  onSend: (text: string) => Promise<string | null>;
};

export function SessionReplyBar({
  desktopId,
  online,
  demo,
  working,
  stopOutdated,
  agent,
  sessionKey,
  caps,
  capsError,
  capsChecking,
  about,
  accessory,
  onRecheck,
  onStop,
  onSend,
}: Props) {
  const t = useText();
  const notice = replyNotice(caps);
  const availability = resolveReplyAvailability({ online, working, caps, capsError, about, demo });

  const handleAction = useCallback(
    (kind: ReplyActionKind) => {
      if (kind === "recheck") {
        void onRecheck().then(() => announcePolite(t("a11yReplyRecheckDone")));
        return;
      }
      if (kind === "open-desktop") {
        if (desktopId) connection.focus(desktopId);
        router.push("/desktop");
        return;
      }
      router.push("/computers");
    },
    [desktopId, onRecheck, t],
  );

  if (availability.block && availability.block.kind !== "legacy-cannot-reply") {
    return <ReplyBlockedCard block={availability.block} agent={agent} checking={capsChecking} onAction={handleAction} />;
  }

  const legacyDisabledText = availability.block?.kind === "legacy-cannot-reply" ? t(availability.block.titleKey) : null;
  const composerHint = !online
    ? t("outboxOfflineHint")
    : availability.screenLocked
      ? t("composerLockedHint")
      : stopOutdated
        ? t("composerStopOldDesktop")
        : notice === "sessionBringsToFront"
          ? t(notice)
          : null;
  const lockedAction = online && availability.screenLocked
    ? {
        label: capsChecking ? t("replyActionRechecking") : t("composerCheckUnlock"),
        busy: capsChecking,
        onPress: () => handleAction("recheck"),
      }
    : null;

  return (
    <Composer
      placeholder={t("sessionReplyTo", { agent })}
      disabledText={legacyDisabledText}
      hint={composerHint}
      lockedQueue={online && availability.screenLocked}
      lockedAction={lockedAction}
      accessory={accessory}
      working={working}
      online={online}
      sessionKey={sessionKey}
      onStop={onStop}
      onSend={onSend}
    />
  );
}
