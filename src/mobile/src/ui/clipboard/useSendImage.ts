import { useCallback, useRef, useState } from "react";
import { Alert, Linking } from "react-native";
import { CLIP_IMAGE_SEND_METHODS, clipImageErrorKey, clipboardImageLimit, validatePickedImage } from "../../core/clipboardImage.ts";
import { errorCode } from "../../core/connection.ts";
import { sendFile, sizeText, transferError, type Abort } from "../../core/fileTransfer.ts";
import { pickClipboardImage } from "../../core/pickClipboardImage.ts";
import { useConnection } from "../../core/useConnection.ts";
import { useLang, useText } from "../../i18n/useText.ts";
import { hapticError, hapticSuccess } from "../haptics.ts";
import { clipCall } from "./useClipboard.ts";

export type ImageSendJob = { id: string; done: number; total: number };

const call = (method: string, params?: Record<string, unknown>) => clipCall<unknown>(method, params);

export function useSendImage(maxImageBytes: number | null, onSent: () => void) {
  const t = useText();
  const lang = useLang();
  const link = useConnection().link;
  const [job, setJob] = useState<ImageSendJob | null>(null);
  const current = useRef<Abort | null>(null);

  const sendFrom = useCallback(async (from: "library" | "camera") => {
    if (current.current) {
      hapticError();
      Alert.alert(t("clipFailedTitle"), t("clipImageBusy"));
      return;
    }
    let picked;
    try {
      picked = await pickClipboardImage(from);
    } catch {
      hapticError();
      Alert.alert(t("clipFailedTitle"), t("filesPickFailed"));
      return;
    }
    if (picked.status === "cancelled") return;
    if (picked.status === "cameraDenied") {
      hapticError();
      Alert.alert(t("clipImageCameraDeniedTitle"), t("clipImageCameraDeniedBody"), [
        { text: t("clipCancel"), style: "cancel" },
        { text: t("scanOpenSettings"), onPress: () => void Linking.openSettings().catch(() => undefined) },
      ]);
      return;
    }

    const limit = clipboardImageLimit(maxImageBytes, link);
    const verdict = validatePickedImage(
      { mime: picked.mime, bytes: picked.source.bytes, width: picked.width, height: picked.height },
      limit,
    );
    if (!verdict.ok) {
      picked.source.close?.();
      hapticError();
      if (verdict.reason === "tooLarge") {
        Alert.alert(t("clipFailedTitle"), t("clipImageTooLarge", { max: sizeText(limit, lang) }));
      } else if (verdict.reason === "tooWide") {
        Alert.alert(t("clipFailedTitle"), t("clipImageTooWide"));
      } else if (verdict.reason === "empty") {
        Alert.alert(t("clipFailedTitle"), t("clipImageEmpty"));
      } else {
        Alert.alert(t("clipFailedTitle"), t("clipImageUnsupportedFormat"));
      }
      return;
    }

    const abort: Abort = { aborted: false };
    current.current = abort;
    const total = picked.source.bytes;
    setJob({ id: "upload", done: 0, total });
    let shown = -1;
    try {
      const startParams: Record<string, unknown> = {
        mime: verdict.mime,
        bytes: total,
        ...(picked.width > 0 ? { width: picked.width } : {}),
        ...(picked.height > 0 ? { height: picked.height } : {}),
      };
      await sendFile(call, picked.source, {
        abort,
        methods: CLIP_IMAGE_SEND_METHODS,
        startParams,
        onProgress: (done, full) => {
          const percent = full ? Math.floor((done * 100) / full) : 100;
          if (percent === shown) return;
          shown = percent;
          setJob({ id: "upload", done, total: full });
        },
      });
      hapticSuccess();
      onSent();
    } catch (failure) {
      const code = errorCode(failure);
      if (code !== "CANCELLED") {
        hapticError();
        const key = clipImageErrorKey(code);
        const body = key === "clipImageTooLarge" ? t(key, { max: sizeText(limit, lang) }) : t(key);
        Alert.alert(t("clipFailedTitle"), body);
      }
    } finally {
      current.current = null;
      setJob(null);
    }
  }, [lang, link, maxImageBytes, onSent, t]);

  const cancel = useCallback(() => {
    if (current.current) current.current.aborted = true;
  }, []);

  return { job, sending: job !== null, sendFrom, cancel };
}

export { transferError };
