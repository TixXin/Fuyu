import { router } from "expo-router";
import { useCallback, type ReactNode } from "react";
import type { LinkKind } from "../../core/client.ts";
import { connection } from "../../core/connection.ts";
import { canShowAttachmentEntry, type DraftAttachment } from "../../core/sessionAttachments.ts";
import { useText } from "../../i18n/useText.ts";
import { announcePolite } from "../useStatusAnnouncements.ts";
import { AttachmentPermissionModal, AttachmentPickerSheet } from "./AttachmentPickerSheet.tsx";
import { AttachmentPreviewModal } from "./AttachmentStrip.tsx";
import { Composer } from "./Composer.tsx";
import { replyNotice } from "./desktopReply.ts";
import { ReplyBlockedCard } from "./ReplyBlockedCard.tsx";
import { resolveReplyAvailability, type ReplyActionKind } from "./replyState.ts";
import type { SessionCaps } from "./useReplyCapabilities.ts";
import { useSessionAttachments } from "./useSessionAttachments.ts";

type Props = {
  desktopId: string | null;
  online: boolean;
  linkKind: LinkKind | null;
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
  onSend: (text: string, attachments: readonly DraftAttachment[]) => Promise<string | null>;
};

export function SessionReplyBar({
  desktopId,
  online,
  linkKind,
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
  const attach = useSessionAttachments({ desktopId, sessionKey, linkKind, about });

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

  const handleSend = useCallback(
    async (text: string): Promise<string | null> => {
      const failure = await onSend(text, attach.items);
      if (!failure) attach.clearItems();
      return failure;
    },
    [attach, onSend],
  );

  if (availability.block && availability.block.kind !== "legacy-cannot-reply") {
    return <ReplyBlockedCard block={availability.block} agent={agent} checking={capsChecking} onAction={handleAction} />;
  }

  const legacyDisabledText = availability.block?.kind === "legacy-cannot-reply" ? t(availability.block.titleKey) : null;
  const canAttach = canShowAttachmentEntry({
    online,
    demo,
    canCompose: availability.canCompose,
    legacyDisabled: Boolean(legacyDisabledText),
    about,
    rememberedSupport: attach.rememberedSupport,
  });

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
    <>
      <Composer
        placeholder={t("sessionReplyTo", { agent })}
        disabledText={legacyDisabledText}
        hint={composerHint}
        attachmentProblem={attach.errorText}
        lockedQueue={online && availability.screenLocked}
        lockedAction={lockedAction}
        accessory={accessory}
        canAttach={canAttach}
        attachments={attach.items}
        onAttachPress={attach.openPicker}
        onRemoveAttachment={attach.removeItem}
        onPreviewAttachment={attach.openPreview}
        working={working}
        online={online}
        sessionKey={sessionKey}
        onStop={onStop}
        onSend={handleSend}
      />
      <AttachmentPickerSheet
        open={attach.pickerOpen}
        onClose={attach.closePicker}
        onSelect={(choice) => void attach.selectSource(choice)}
      />
      <AttachmentPreviewModal item={attach.previewItem} onClose={attach.closePreview} onRemove={attach.removeItem} />
      <AttachmentPermissionModal kind={attach.deniedKind} onClose={attach.closeDenied} />
    </>
  );
}
