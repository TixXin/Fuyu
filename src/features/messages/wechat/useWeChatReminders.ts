import { useErrorText, useTranslation } from "../../../i18n";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { setSourceEnabled } from "../plugin/useSourceSwitches";
import { clearWeChatReminders, launchWeChat, listenWeChatReminderChanged, setWeChatExposeUi, setWeChatHideTaskbarButton, setWeChatWatchFilter, type ChatMessage, type ReminderSnapshot } from "./api";
import {
  isWeChatExposeUiEnabled,
  isWeChatHideTaskbarButtonEnabled,
  isWeChatWatchAllowMentionsEnabled,
  loadWeChatWatchContacts,
  saveWeChatExposeUiEnabled,
  saveWeChatHideTaskbarButtonEnabled,
  saveWeChatWatchAllowMentionsEnabled,
  saveWeChatWatchContacts,
} from "./storage";
import { normalizeWatchContacts } from "./watchFilter";
import { useWeChatAutoClear } from "./useWeChatAutoClear";

const EMPTY_SNAPSHOT: ReminderSnapshot = {
  revision: 0, enabled: false, status: "disabled", pending: false,
  lastAttentionAt: null, error: null, message: null, items: [], exposeUi: false, exposeStatus: null,
  hideTaskbarButton: false,
};

export function useWeChatReminders(canPreview: boolean) {
  const t = useTranslation();
  const errorText = useErrorText();
  const errorTextRef = useRef(errorText);
  useLayoutEffect(() => { errorTextRef.current = errorText; }, [errorText]);
  const [snapshot, setSnapshot] = useState(EMPTY_SNAPSHOT);
  const [watchContacts, setWatchContacts] = useState(loadWeChatWatchContacts);
  const [watchAllowMentions, setWatchAllowMentions] = useState(isWeChatWatchAllowMentionsEnabled);
  const [busy, setBusy] = useState(isTauri);
  const [actionError, setActionError] = useState<string | null>(null);
  const [previewReceivedAt, setPreviewReceivedAt] = useState<number | null>(null);
  const [previewMessage, setPreviewMessage] = useState<ChatMessage | null>(null);
  const canPreviewRef = useRef(canPreview);
  const revisionRef = useRef(-1);
  const attentionRef = useRef<number | null>(null);
  const messageAtRef = useRef<number | null>(null);
  const actionPending = useRef(false);
  useWeChatAutoClear();

  useLayoutEffect(() => {
    canPreviewRef.current = canPreview;
    if (!canPreview) setPreviewReceivedAt(null);
  }, [canPreview]);

  const acceptSnapshot = useCallback((next: ReminderSnapshot) => {
    if (next.revision < revisionRef.current) return false;
    revisionRef.current = next.revision;
    attentionRef.current = next.lastAttentionAt;
    messageAtRef.current = next.message?.at ?? null;
    setSnapshot({ ...next, items: next.items ?? [] });
    return true;
  }, []);

  useEffect(() => {
    if (!isTauri()) return;
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    void (async () => {
      unlisten = await listenWeChatReminderChanged(({ payload }) => {
        const newlyPending = payload.snapshot.pending
          && payload.snapshot.lastAttentionAt !== attentionRef.current;
        const message = payload.snapshot.message;
        const newMessage = message !== null && message.at !== messageAtRef.current;
        if (cancelled || !acceptSnapshot(payload.snapshot)) return;
        if (!payload.snapshot.enabled || !payload.snapshot.pending
          || payload.snapshot.status !== "listening" || !payload.windowVisible || !canPreviewRef.current) {
          setPreviewReceivedAt(null);
        } else if (newMessage) {
          setPreviewMessage(message);
          setPreviewReceivedAt((prev) => {
            const now = Date.now();
            return prev !== null && now <= prev ? prev + 1 : now;
          });
        } else if (newlyPending) {
          setPreviewMessage(null);
          setPreviewReceivedAt((prev) => {
            const now = Date.now();
            return prev !== null && now <= prev ? prev + 1 : now;
          });
        }
      });
      if (cancelled) { unlisten(); return; }
      const next = await setWeChatExposeUi(isWeChatExposeUiEnabled());
      if (!cancelled) acceptSnapshot(next);
      const hidden = await setWeChatHideTaskbarButton(isWeChatHideTaskbarButtonEnabled());
      if (!cancelled) acceptSnapshot(hidden);
      const filtered = await setWeChatWatchFilter(loadWeChatWatchContacts(), isWeChatWatchAllowMentionsEnabled());
      if (!cancelled && filtered) acceptSnapshot(filtered);
    })().catch((error: unknown) => {
      if (!cancelled) setActionError(errorTextRef.current(error));
    }).finally(() => {
      if (!cancelled) setBusy(false);
    });
    return () => { cancelled = true; unlisten?.(); };
  }, [acceptSnapshot]);

  useEffect(() => {
    if (previewReceivedAt === null) return;
    const timer = window.setTimeout(() => setPreviewReceivedAt(null),
      Math.max(0, previewReceivedAt + 5_000 - Date.now()));
    return () => window.clearTimeout(timer);
  }, [previewReceivedAt]);

  const run = useCallback(async (action: () => Promise<void>) => {
    if (actionPending.current) return;
    if (!isTauri()) {
      setActionError(t.wechat.desktopOnly);
      return false;
    }
    actionPending.current = true;
    setBusy(true);
    setActionError(null);
    try {
      await action();
      return true;
    } catch (error) {
      setActionError(errorText(error));
      return false;
    } finally {
      actionPending.current = false;
      setBusy(false);
    }
  }, [errorText, t]);

  const setEnabled = useCallback((enabled: boolean) => run(async () => {
    await setSourceEnabled("wechat", enabled);
    if (!enabled) setPreviewReceivedAt(null);
  }), [run]);

  const setExposeUi = useCallback((enabled: boolean) => run(async () => {
    acceptSnapshot(await setWeChatExposeUi(enabled));
    saveWeChatExposeUiEnabled(enabled);
  }), [acceptSnapshot, run]);

  const setHideTaskbarButton = useCallback((enabled: boolean) => run(async () => {
    acceptSnapshot(await setWeChatHideTaskbarButton(enabled));
    saveWeChatHideTaskbarButtonEnabled(enabled);
  }), [acceptSnapshot, run]);

  const setWatchFilter = useCallback((contacts: readonly string[], allowMentions: boolean) => {
    const normalized = normalizeWatchContacts(contacts);
    saveWeChatWatchContacts(normalized);
    saveWeChatWatchAllowMentionsEnabled(allowMentions);
    setWatchContacts(normalized);
    setWatchAllowMentions(allowMentions);
    return run(async () => {
      const next = await setWeChatWatchFilter(normalized, allowMentions);
      if (next) acceptSnapshot(next);
    });
  }, [acceptSnapshot, run]);

  const clear = useCallback(() => run(async () => {
    acceptSnapshot(await clearWeChatReminders());
    setPreviewReceivedAt(null);
  }), [acceptSnapshot, run]);

  const openWeChat = useCallback((chat?: string | null, account?: string | null) => run(async () => {
    await launchWeChat(chat, account);
    setPreviewReceivedAt(null);
  }), [run]);

  const dismissPreview = useCallback(() => setPreviewReceivedAt(null), []);
  const localizedSnapshot = useMemo(
    () => ({
      ...snapshot,
      error: snapshot.error ? errorText(snapshot.error) : null,
      exposeStatus: snapshot.exposeStatus ? errorText(snapshot.exposeStatus) : null,
    }),
    [errorText, snapshot],
  );

  const showing = canPreview && snapshot.pending && previewReceivedAt !== null;
  return {
    snapshot: localizedSnapshot, watchContacts, watchAllowMentions, busy, actionError, setEnabled, setExposeUi, setHideTaskbarButton, setWatchFilter, openWeChat, clear, dismissPreview,
    previewReceivedAt: showing ? previewReceivedAt : null,
    previewMessage: showing ? previewMessage : null,
  };
}

export type WeChatRemindersController = ReturnType<typeof useWeChatReminders>;
