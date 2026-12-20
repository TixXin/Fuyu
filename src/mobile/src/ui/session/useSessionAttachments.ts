import { useCallback, useEffect, useState } from "react";
import type { LinkKind } from "../../core/client.ts";
import { getDesktopAttachmentSupport, rememberDesktopAttachmentSupport } from "../../core/desktopAttachmentCaps.ts";
import { sizeText } from "../../core/fileTransfer.ts";
import {
  pickAttachmentFromCamera,
  pickAttachmentsFromAlbum,
  pickAttachmentsFromFiles,
  type PickAttachmentResult,
} from "../../core/pickSessionAttachments.ts";
import {
  ATTACHMENT_MAX_COUNT,
  attachmentByteLimit,
  supportsSessionAttachments,
  validateAttachmentsToAdd,
  type DraftAttachment,
} from "../../core/sessionAttachments.ts";
import { useLang, useText } from "../../i18n/useText.ts";
import { hapticError, hapticTap } from "../haptics.ts";
import { announcePolite } from "../useStatusAnnouncements.ts";
import type { AttachmentPermissionKind, AttachmentSourceChoice } from "./AttachmentPickerSheet.tsx";

export function useSessionAttachments(input: {
  desktopId: string | null;
  sessionKey: string;
  linkKind: LinkKind | null;
  about: { methods?: string[] } | null;
}) {
  const { desktopId, sessionKey, linkKind, about } = input;
  const t = useText();
  const lang = useLang();
  const [items, setItems] = useState<DraftAttachment[]>([]);
  const [pickerOpen, setPickerOpen] = useState(false);
  const [previewItem, setPreviewItem] = useState<DraftAttachment | null>(null);
  const [deniedKind, setDeniedKind] = useState<AttachmentPermissionKind | null>(null);
  const [errorText, setErrorText] = useState<string | null>(null);

  useEffect(() => {
    if (desktopId && about && Array.isArray(about.methods)) {
      rememberDesktopAttachmentSupport(desktopId, supportsSessionAttachments(about));
    }
  }, [desktopId, about]);

  useEffect(() => {
    setItems([]);
    setPickerOpen(false);
    setPreviewItem(null);
    setDeniedKind(null);
    setErrorText(null);
  }, [sessionKey]);

  const rememberedSupport = getDesktopAttachmentSupport(desktopId);

  const openPicker = useCallback(() => {
    setErrorText(null);
    if (items.length >= ATTACHMENT_MAX_COUNT) {
      hapticError();
      const message = t("attachErrTooMany", { max: ATTACHMENT_MAX_COUNT });
      setErrorText(message);
      announcePolite(message);
      return;
    }
    hapticTap();
    setPickerOpen(true);
  }, [items.length, t]);

  const applyPickResult = useCallback(
    (result: PickAttachmentResult) => {
      if (result.status === "cancelled") return;
      if (result.status === "photoDenied") {
        setDeniedKind("photo");
        return;
      }
      if (result.status === "cameraDenied") {
        setDeniedKind("camera");
        return;
      }
      if (result.status === "failed") {
        hapticError();
        setErrorText(t("attachPickFailed"));
        return;
      }
      const maxBytes = attachmentByteLimit(linkKind);
      setItems((prev) => {
        const checked = validateAttachmentsToAdd(prev, result.items, maxBytes);
        if (checked.rejectedTooLarge) {
          hapticError();
          const key = linkKind === "relay" ? "attachErrTooLargeRelay" : "attachErrTooLargeDirect";
          const message = t(key, { name: checked.rejectedTooLarge.name, limit: sizeText(maxBytes, lang) });
          setErrorText(message);
          announcePolite(message);
        } else if (checked.overflowed) {
          hapticError();
          const message = t("attachErrTooMany", { max: ATTACHMENT_MAX_COUNT });
          setErrorText(message);
          announcePolite(message);
        } else {
          setErrorText(null);
        }
        return checked.accepted.length ? [...prev, ...checked.accepted] : prev;
      });
    },
    [lang, linkKind, t],
  );

  const selectSource = useCallback(
    async (choice: AttachmentSourceChoice) => {
      const remaining = Math.max(1, ATTACHMENT_MAX_COUNT - items.length);
      const result =
        choice === "album"
          ? await pickAttachmentsFromAlbum(remaining)
          : choice === "camera"
            ? await pickAttachmentFromCamera()
            : await pickAttachmentsFromFiles();
      applyPickResult(result);
    },
    [applyPickResult, items.length],
  );

  const removeItem = useCallback((id: string) => {
    setItems((prev) => prev.filter((item) => item.id !== id));
    setErrorText(null);
  }, []);

  const clearItems = useCallback(() => {
    setItems([]);
    setPreviewItem(null);
    setErrorText(null);
  }, []);

  return {
    items,
    rememberedSupport,
    pickerOpen,
    previewItem,
    deniedKind,
    errorText,
    openPicker,
    closePicker: () => setPickerOpen(false),
    selectSource,
    openPreview: setPreviewItem,
    closePreview: () => setPreviewItem(null),
    closeDenied: () => setDeniedKind(null),
    removeItem,
    clearItems,
  };
}
