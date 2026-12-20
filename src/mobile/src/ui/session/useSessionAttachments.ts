import { useCallback, useEffect, useRef, useState } from "react";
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
  findOversizedAttachment,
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
  online?: boolean;
  linkKind: LinkKind | null;
  about: { methods?: string[] } | null;
}) {
  const { desktopId, sessionKey, online = true, linkKind, about } = input;
  const t = useText();
  const lang = useLang();
  const [items, setItems] = useState<DraftAttachment[]>([]);
  const [preparing, setPreparing] = useState(false);
  const [pickerOpen, setPickerOpen] = useState(false);
  const [previewItem, setPreviewItem] = useState<DraftAttachment | null>(null);
  const [deniedKind, setDeniedKind] = useState<AttachmentPermissionKind | null>(null);
  const [errorText, setErrorText] = useState<string | null>(null);
  const itemsRef = useRef<DraftAttachment[]>([]);
  itemsRef.current = items;
  const pickSeqRef = useRef(0);

  useEffect(() => {
    if (desktopId && about && Array.isArray(about.methods)) {
      rememberDesktopAttachmentSupport(desktopId, supportsSessionAttachments(about));
    }
  }, [desktopId, about]);

  useEffect(() => {
    pickSeqRef.current += 1;
    itemsRef.current = [];
    setItems([]);
    setPreparing(false);
    setPickerOpen(false);
    setPreviewItem(null);
    setDeniedKind(null);
    setErrorText(null);
  }, [sessionKey]);

  const rememberedSupport = getDesktopAttachmentSupport(desktopId);

  const openPicker = useCallback(() => {
    if (preparing) return;
    setErrorText(null);
    if (itemsRef.current.length >= ATTACHMENT_MAX_COUNT) {
      hapticError();
      const message = t("attachErrTooMany", { max: ATTACHMENT_MAX_COUNT });
      setErrorText(message);
      announcePolite(message);
      return;
    }
    hapticTap();
    setPickerOpen(true);
  }, [preparing, t]);

  const applyPickResult = useCallback(
    (result: PickAttachmentResult) => {
      if (result.status === "cancelled") return;
      if (result.status === "photoDenied") {
        hapticError();
        setDeniedKind("photo");
        announcePolite(t("attachPhotoDeniedTitle"));
        return;
      }
      if (result.status === "cameraDenied") {
        hapticError();
        setDeniedKind("camera");
        announcePolite(t("attachCameraDeniedTitle"));
        return;
      }
      if (result.status === "cameraUnavailable") {
        hapticError();
        const message = t("attachCameraUnavailable");
        setErrorText(message);
        announcePolite(message);
        return;
      }
      if (result.status === "failed") {
        hapticError();
        const message = t("attachPickFailed");
        setErrorText(message);
        announcePolite(message);
        return;
      }
      const maxBytes = attachmentByteLimit(linkKind);
      const checked = validateAttachmentsToAdd(itemsRef.current, result.items, maxBytes);
      if (checked.accepted.length) {
        const next = [...itemsRef.current, ...checked.accepted];
        itemsRef.current = next;
        setItems(next);
      }
      if (checked.rejectedTooLarge) {
        hapticError();
        const key = linkKind === "relay" ? "attachErrTooLargeRelay" : "attachErrTooLargeDirect";
        const message = t(key, { name: checked.rejectedTooLarge.name, limit: sizeText(maxBytes, lang) });
        setErrorText(message);
        announcePolite(message);
      } else if (checked.rejectedUnreadable) {
        hapticError();
        const message = t("attachPickFailed");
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
    },
    [lang, linkKind, t],
  );

  const selectSource = useCallback(
    async (choice: AttachmentSourceChoice) => {
      const seq = pickSeqRef.current;
      const remaining = Math.max(1, ATTACHMENT_MAX_COUNT - itemsRef.current.length);
      const maxBytes = attachmentByteLimit(linkKind);
      setPreparing(true);
      try {
        const result =
          choice === "album"
            ? await pickAttachmentsFromAlbum(remaining, maxBytes)
            : choice === "camera"
              ? await pickAttachmentFromCamera(maxBytes)
              : await pickAttachmentsFromFiles(maxBytes);
        if (pickSeqRef.current !== seq) return;
        applyPickResult(result);
      } finally {
        if (pickSeqRef.current === seq) setPreparing(false);
      }
    },
    [applyPickResult, linkKind],
  );

  const validateBeforeSend = useCallback((): string | null => {
    if (preparing) return t("attachPreparing");
    if (!online || !itemsRef.current.length) return null;
    const maxBytes = attachmentByteLimit(linkKind);
    const over = findOversizedAttachment(itemsRef.current, maxBytes);
    if (!over) return null;
    const key = linkKind === "relay" ? "attachErrTooLargeRelay" : "attachErrTooLargeDirect";
    return t(key, { name: over.name, limit: sizeText(maxBytes, lang) });
  }, [lang, linkKind, online, preparing, t]);

  const handleOpenSettingsFailed = useCallback(
    (kind: AttachmentPermissionKind) => {
      const message = t(kind === "photo" ? "attachPhotoDeniedBody" : "attachCameraDeniedBody");
      setErrorText(message);
      announcePolite(message);
    },
    [t],
  );

  const removeItem = useCallback((id: string) => {
    const next = itemsRef.current.filter((item) => item.id !== id);
    itemsRef.current = next;
    setItems(next);
    setErrorText(null);
  }, []);

  const clearItems = useCallback(() => {
    itemsRef.current = [];
    setItems([]);
    setPreviewItem(null);
    setErrorText(null);
  }, []);

  return {
    items,
    preparing,
    rememberedSupport,
    pickerOpen,
    previewItem,
    deniedKind,
    errorText,
    openPicker,
    closePicker: () => setPickerOpen(false),
    selectSource,
    validateBeforeSend,
    handleOpenSettingsFailed,
    openPreview: setPreviewItem,
    closePreview: () => setPreviewItem(null),
    closeDenied: () => setDeniedKind(null),
    removeItem,
    clearItems,
  };
}
