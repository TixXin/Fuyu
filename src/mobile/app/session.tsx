import { Redirect, useLocalSearchParams } from "expo-router";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ActivityIndicator, FlatList, Keyboard, KeyboardAvoidingView, Pressable, StyleSheet, Text, View } from "react-native";
import { biometricApproval } from "../src/core/biometricAuth.ts";
import { computerOf, connection, errorCode } from "../src/core/connection.ts";
import { stageOutboxAttachments } from "../src/core/outboxAttachmentFiles.ts";
import { effortChoices, fitChoice, modelChoices, permissionChoices, promptParams, rememberChoice, rememberedChoice, type PromptCaps, type PromptChoice } from "../src/core/promptOptions.ts";
import { normalizeSessionParams } from "../src/core/routeParams.ts";
import { sendQueue, useSessionQueue } from "../src/core/sendQueue.ts";
import type { DraftAttachment } from "../src/core/sessionAttachments.ts";
import { supportsEarlierPaging } from "../src/core/transcriptSync.ts";
import { errorKey, useConnection } from "../src/core/useConnection.ts";
import { useRpc } from "../src/core/useRpc.ts";
import { useText } from "../src/i18n/useText.ts";
import { useTheme } from "../src/theme/useTheme.ts";
import { providerName } from "../src/ui/agents.ts";
import { useApprovals } from "../src/ui/approvals/useApprovals.ts";
import { CacheSyncBanner } from "../src/ui/CacheSyncBanner.tsx";
import { SESSION_MAX_WIDTH } from "../src/ui/layout.ts";
import { useLoadingTimeout } from "../src/ui/StateNotice.tsx";
import { ToastBanner } from "../src/ui/ToastBanner.tsx";
import { useReducedMotion } from "../src/ui/useReducedMotion.ts";
import { ConnectionBanner } from "../src/ui/session/ConnectionBanner.tsx";
import { JumpToLatest } from "../src/ui/session/JumpToLatest.tsx";
import { ChangesCard } from "../src/ui/session/ChangesCard.tsx";
import { stopFailureKey } from "../src/ui/session/failureText.ts";
import { cleanTranscriptMessages } from "../src/ui/session/messageClean.ts";
import { MessageView } from "../src/ui/session/MessageView.tsx";
import { ModeBar } from "../src/ui/session/ModeBar.tsx";
import { OutboxList } from "../src/ui/session/OutboxList.tsx";
import { pairTools } from "../src/ui/session/pairTools.ts";
import { SessionBodyNotice } from "../src/ui/session/SessionBodyNotice.tsx";
import { SessionHeader } from "../src/ui/session/SessionHeader.tsx";
import { sentAttachments } from "../src/ui/session/sentAttachments.ts";
import { SessionMuteButton } from "../src/ui/session/SessionMuteButton.tsx";
import { formatSessionSubtitle, isOutdatedMethodError, latestMessageSeq, resolveEarlierFooterState, resolveSessionBodyState, resolveSessionTitle, shouldHideStopForOldDesktop } from "../src/ui/session/sessionControl.ts";
import { filterMessagesForViewport, selectStreamDraftForViewport, selectWorkingForViewport } from "../src/ui/session/sessionScroll.ts";
import { StreamingBubble } from "../src/ui/session/StreamingBubble.tsx";
import { supportsToolOutputMethod } from "../src/ui/session/toolOutput.ts";
import { shouldDropStaleDraft, STREAM_STALE_MS } from "../src/ui/session/transcriptStream.ts";
import { buildTurns, type TurnRow } from "../src/ui/session/turns.ts";
import { useSessionLive } from "../src/ui/session/useSessionLive.ts";
import { useSessionScroll } from "../src/ui/session/useSessionScroll.ts";
import { ToolOutputProvider } from "../src/ui/session/useToolOutput.tsx";
import { useTranscript, type Transcript } from "../src/ui/session/useTranscript.ts";
import { WorkGroupCard } from "../src/ui/session/WorkGroupCard.tsx";
import { WorkingStatusRow } from "../src/ui/session/WorkingStatusRow.tsx";
import { SessionTray } from "../src/ui/session/SessionTray.tsx";
import { SessionReplyBar } from "../src/ui/session/SessionReplyBar.tsx";
import { useReplyCapabilities } from "../src/ui/session/useReplyCapabilities.ts";
import { useSessionPushState } from "../src/ui/session/useSessionPushState.ts";
import { useSessionEdits } from "../src/ui/session/useSessionEdits.tsx";
import { useSessionUsage } from "../src/ui/usage/useSessionUsage.tsx";

const EMPTY_STREAMED_IDS: ReadonlySet<string> = new Set();
const NOOP = () => undefined;
const EMPTY_TRANSCRIPT: Transcript = {
  messages: null,
  problem: null,
  cachedSyncedAt: null,
  canLoadEarlier: false,
  earlierLimited: false,
  loadingEarlier: false,
  loadEarlier: NOOP,
  streamDraft: null,
  streamedIds: EMPTY_STREAMED_IDS,
  clearStreamDraft: NOOP,
};

function TranscriptSlot({
  desktopId,
  provider,
  sessionId,
  online,
  pagedHistory,
  onSync,
}: {
  desktopId: string | null;
  provider: string;
  sessionId: string;
  online: boolean;
  pagedHistory: boolean;
  onSync: (value: Transcript) => void;
}) {
  const { messages, problem, cachedSyncedAt, canLoadEarlier, earlierLimited, loadingEarlier, loadEarlier, streamDraft, streamedIds, clearStreamDraft } = useTranscript(
    desktopId,
    provider,
    sessionId,
    online,
    pagedHistory,
  );
  useEffect(() => {
    onSync({ messages, problem, cachedSyncedAt, canLoadEarlier, earlierLimited, loadingEarlier, loadEarlier, streamDraft, streamedIds, clearStreamDraft });
  }, [messages, problem, cachedSyncedAt, canLoadEarlier, earlierLimited, loadingEarlier, loadEarlier, streamDraft, streamedIds, clearStreamDraft, onSync]);
  return null;
}

export default function SessionScreen() {
  const palette = useTheme();
  const t = useText();
  const { desktopId: paramDesktopId, provider, sessionId, title, light, cwd: paramCwd, pending } = normalizeSessionParams(useLocalSearchParams());
  const snap = useConnection();
  const computer = computerOf(snap, paramDesktopId);
  const desktopId = computer?.id ?? null;
  const link = computer?.state ?? "offline";
  const linkKind = computer?.link ?? null;
  const online = link === "online";
  const sessionKey = `${desktopId ?? ""}:${provider}:${sessionId}`;
  const [retryNonce, setRetryNonce] = useState(0);
  const [transcript, setTranscript] = useState<Transcript>(EMPTY_TRANSCRIPT);
  const about = useRpc<{ methods?: string[]; features?: string[] }>("desktop.about", undefined, [], online, desktopId);
  const canFetchFull = supportsToolOutputMethod(about.data);
  const { messages, problem, cachedSyncedAt, canLoadEarlier, earlierLimited, loadingEarlier, loadEarlier, streamDraft, streamedIds, clearStreamDraft } = transcript;
  const earlierFooter = resolveEarlierFooterState({ canLoadEarlier, loadingEarlier, earlierLimited });
  const [choice, setChoice] = useState<PromptChoice>(() => rememberedChoice(provider, sessionId));
  const live = useSessionLive(desktopId, provider, sessionId, light, online);
  const { caps, capsError, checking: capsChecking, recheck: recheckCaps } = useReplyCapabilities({
    online,
    desktopId,
    epoch: computer?.epoch ?? 0,
    provider,
    sessionId,
    working: live.working,
  });
  const efforts = useMemo(() => effortChoices(caps), [caps]);
  const models = useMemo(() => modelChoices(caps, (messages ?? []).map((item) => item.model)), [caps, messages]);
  const permissions = useMemo(() => permissionChoices(caps), [caps]);
  const seenModel = useMemo(() => [...(messages ?? [])].reverse().find((item) => item.model)?.model, [messages]);
  const fitted = fitChoice(choice, efforts, models, permissions);
  const { approvals, deciding, decide } = useApprovals();
  const pinned = useMemo(
    () => approvals.filter((item) => item.desktopId === desktopId && item.sessionId === sessionId),
    [approvals, desktopId, sessionId],
  );
  const approvalKeys = useMemo(() => pinned.map((item) => item.key), [pinned]);
  const [bodyHeight, setBodyHeight] = useState(0);
  const [toast, setToast] = useState<string | null>(null);
  useEffect(() => {
    if (!toast) return undefined;
    const timer = setTimeout(() => setToast(null), 1800);
    return () => clearTimeout(timer);
  }, [toast]);
  const showCopied = useCallback(() => setToast(t("sessionCopiedMessage")), [t]);
  const sessionPush = useSessionPushState({ desktopId, provider, sessionId, demo: snap.demo });
  const onToggleMute = useCallback(() => setToast(t(sessionPush.toggleMute() ? "sessionMutedToast" : "sessionUnmutedToast")), [sessionPush, t]);
  const hasVisibleStream = Boolean(streamDraft && (streamDraft.text.trim().length > 0 || streamDraft.thinking.trim().length > 0));
  const streamKey =
    hasVisibleStream && streamDraft
      ? `${streamDraft.streamId}:${streamDraft.seq}:${streamDraft.text.length}:${streamDraft.thinking.length}:${streamDraft.phase}`
      : null;
  const firstSeq = useRef<number | null>(null);
  const listRef = useRef<FlatList<TurnRow>>(null);
  const latestSeq = useMemo(() => latestMessageSeq(messages), [messages]);
  const reducedMotion = useReducedMotion();
  const scroll = useSessionScroll({
    listRef,
    sessionKey,
    latestSeq,
    streamDraft,
    streamKey,
    working: live.working,
    approvalKeys,
    loadingEarlier,
    reducedMotion,
  });
  const viewMessages = useMemo(() => filterMessagesForViewport(messages, scroll.frozen), [messages, scroll.frozen]);
  const viewStreamDraft = selectStreamDraftForViewport(streamDraft, scroll.frozen);
  const viewWorking = selectWorkingForViewport(live.working, scroll.frozen);
  const rows = useMemo(
    () => (viewMessages ? buildTurns(pairTools(cleanTranscriptMessages(viewMessages)), viewWorking, viewStreamDraft).reverse() : []),
    [viewMessages, viewWorking, viewStreamDraft],
  );

  useEffect(() => {
    firstSeq.current = null;
    setRetryNonce(0);
    setTranscript(EMPTY_TRANSCRIPT);
  }, [sessionKey]);

  if (firstSeq.current === null && messages !== null) firstSeq.current = latestSeq ?? 0;

  const reloadAbout = about.reload;
  const retryTranscript = useCallback(() => {
    setTranscript(EMPTY_TRANSCRIPT);
    setRetryNonce((value) => value + 1);
    void reloadAbout();
  }, [reloadAbout]);

  const loadingTimedOut = useLoadingTimeout(link !== "offline" && link !== "idle" && messages === null && !problem, `${sessionKey}:${retryNonce}`);
  const bodyState = resolveSessionBodyState({
    link,
    messages,
    problem,
    loadingTimedOut,
    hasLiveOverlay: Boolean(streamDraft || (!pending && live.working) || pinned.length),
    about: about.data,
  });
  useEffect(() => {
    if (!streamDraft || live.working) return undefined;
    const now = Date.now();
    if (shouldDropStaleDraft(streamDraft, false, now)) {
      clearStreamDraft();
      return undefined;
    }
    const waitMs = Math.max(50, STREAM_STALE_MS - (now - streamDraft.updatedAt));
    const timer = setTimeout(clearStreamDraft, waitMs);
    return () => clearTimeout(timer);
  }, [streamDraft, live.working, clearStreamDraft]);
  const pick = async (next: PromptChoice) => {
    if (next.permission !== fitted.permission && !(await biometricApproval.confirmAction(t("biometricPromptMode"), t("cancel")))) return;
    setChoice(next);
    rememberChoice(provider, sessionId, next);
  };

  const queued = useSessionQueue(desktopId ?? "", provider, sessionId);
  const send = async (text: string, attachments: readonly DraftAttachment[] = []): Promise<string | null> => {
    if (!desktopId) return t("pairedOffline");
    if (!(await biometricApproval.confirmAction(t("biometricPromptSend"), t("cancel")))) return t("biometricSendCancelled");
    let staged = undefined;
    if (attachments.length) {
      try {
        staged = await stageOutboxAttachments(attachments, snap.demo);
      } catch {
        return t("attachPickFailed");
      }
      sentAttachments.record(sessionKey, text, attachments);
    }
    await sendQueue.submit({ desktopId, provider, sessionId }, promptParams({ provider, sessionId }, text, fitted, caps), staged);
    if (pinned.length > 0) Keyboard.dismiss();
    scroll.jumpToLatest();
    return null;
  };

  const stop = async (): Promise<string | null> => {
    const client = connection.rpcFor(desktopId);
    if (!online || !client) return t("pairedOffline");
    try {
      const answer = await client.request<{ stopped?: boolean; errorCode?: string }>("control.interrupt", { provider, sessionId });
      return answer?.stopped ? null : t(stopFailureKey(answer) ?? "composerStopFailed");
    } catch (failure) {
      if (isOutdatedMethodError(failure)) return t("composerStopOldDesktop");
      const key = errorKey(errorCode(failure));
      return key ? t(key) : t("composerStopFailed");
    }
  };

  const sessionTitle = resolveSessionTitle(title, live.title, t("sessionsUntitled"));
  const agent = providerName(provider);
  const changes = useSessionEdits({ desktopId, provider, sessionId, title: sessionTitle, messages, canLoadEarlier, earlierLimited, loadingEarlier, loadEarlier });
  const quota = useSessionUsage({ desktopId, online, about: about.data, provider, agent, light: live.light, failureReason: live.failureReason, lastReply: live.lastReply, messages });
  const stopOutdated = shouldHideStopForOldDesktop({ online, working: live.working, canInterrupt: Boolean(caps?.canInterrupt), about: about.data });
  const subtitle = formatSessionSubtitle({
    agent,
    cwd: live.cwd ?? paramCwd,
    remoteHost: live.remoteHost,
    computerName: computer?.paired.desktop.name || t("settingsComputer"),
    showComputer: snap.computers.length > 1 && Boolean(computer),
  });

  if (!provider || !sessionId) return <Redirect href="/" />;
  return (
    <KeyboardAvoidingView behavior="padding" style={[styles.screen, { backgroundColor: palette.background }]}>
      <TranscriptSlot
        key={`${sessionKey}:${retryNonce}`}
        desktopId={desktopId}
        provider={provider}
        sessionId={sessionId}
        online={online}
        pagedHistory={supportsEarlierPaging(about.data)}
        onSync={setTranscript}
      />
      <SessionHeader provider={provider} light={live.light} title={sessionTitle} subtitle={subtitle} right={<View style={styles.headerActions}>{changes.headerButton}{quota.headerRight}<SessionMuteButton muted={sessionPush.muted} onToggle={onToggleMute} /></View>} />
      {quota.banner ? <View style={styles.column}>{quota.banner}</View> : null}
      {cachedSyncedAt !== null ? <View style={styles.column}><CacheSyncBanner syncedAt={cachedSyncedAt} insetHorizontal={12} /></View> : null}
      {bodyState === "ready" ? <View style={styles.column}><ConnectionBanner state={link} desktopId={desktopId} /></View> : null}
      <View style={styles.body} onLayout={(event) => setBodyHeight(event.nativeEvent.layout.height)}>
        {bodyState !== "ready" ? (
          <SessionBodyNotice state={bodyState} problem={problem} pending={pending} sessionKey={sessionKey} onRetry={retryTranscript} onReconnect={() => void connection.reconnect(desktopId ?? undefined)} />
        ) : (
          <View style={styles.listPane}>
            <ToolOutputProvider
              desktopId={desktopId}
              provider={provider}
              sessionId={sessionId}
              online={online}
              link={linkKind}
              canFetchFull={canFetchFull}
            >
              <FlatList
                ref={listRef}
                inverted
                data={rows}
                keyExtractor={(item) => item.id}
                renderItem={({ item }) =>
                  item.kind === "work" ? (
                    <WorkGroupCard group={item} />
                  ) : item.kind === "changes" ? (
                    <ChangesCard files={item.files} steps={item.steps} />
                  ) : item.kind === "stream" ? (
                    <StreamingBubble key={item.draft.streamId} draft={item.draft} paused={Boolean(scroll.frozen)} />
                  ) : (
                    <MessageView
                      message={item.message}
                      fresh={item.message.role !== "user" && item.message.seq > (firstSeq.current ?? Infinity) && !streamedIds.has(item.message.id)}
                      sessionKey={sessionKey}
                      failureReason={live.failureReason}
                      onCopied={showCopied}
                    />
                  )
                }
                contentContainerStyle={styles.list}
                onScroll={scroll.onScroll}
                onScrollBeginDrag={scroll.onScrollBeginDrag}
                onScrollEndDrag={scroll.onScrollEndDrag}
                onMomentumScrollEnd={scroll.onMomentumScrollEnd}
                onContentSizeChange={scroll.onContentSizeChange}
                scrollEventThrottle={16}
                ListHeaderComponent={
                  <View onLayout={scroll.onHeaderLayout}>
                    {live.working && !hasVisibleStream ? (
                      <WorkingStatusRow working={live.working} messages={messages ?? []} turnStartedAt={live.turnStartedAt} hasStreamDraft={false} />
                    ) : null}
                  </View>
                }
                ListFooterComponent={
                  earlierFooter === "loading" || earlierFooter === "button" ? (
                    <Pressable accessibilityRole="button" disabled={earlierFooter === "loading"} onPress={loadEarlier} style={styles.earlier}>
                      {earlierFooter === "loading" ? (
                        <ActivityIndicator size="small" color={palette.textMuted} />
                      ) : (
                        <Text style={[styles.earlierText, { color: palette.accent }]}>{t("sessionLoadEarlier")}</Text>
                      )}
                    </Pressable>
                  ) : earlierFooter === "old-desktop" ? (
                    <View style={styles.earlierNotice}>
                      <Text style={[styles.earlierNoticeText, { color: palette.textMuted }]}>{t("sessionEarlierOldDesktop")}</Text>
                    </View>
                  ) : undefined
                }
              />
            </ToolOutputProvider>
            {scroll.showJump ? <JumpToLatest fresh={scroll.fresh} onPress={scroll.jumpToLatest} /> : null}
            <ToastBanner message={toast} bottom={18} />
          </View>
        )}
        <SessionTray
          sessionKey={sessionKey}
          items={pinned}
          computerLabel={computer?.paired.desktop.name || t("settingsComputer")}
          sessionTitle={sessionTitle}
          deciding={deciding}
          online={online}
          bodyHeight={bodyHeight}
          plan={{ messages, working: live.working, earlier: earlierFooter, onLoadEarlier: loadEarlier }}
          onLayout={scroll.onTrayLayout}
          onDecide={(item, decision, options) => void decide(item, decision, options)}
        />
      </View>
      <View style={styles.column}><OutboxList entries={queued} online={online} linkKind={linkKind} caps={caps} /></View>
      <View onLayout={scroll.onComposerLayout} style={styles.column}>
        <SessionReplyBar
          desktopId={desktopId}
          online={online}
          linkKind={linkKind}
          demo={snap.demo}
          working={live.working}
          stopOutdated={stopOutdated}
          agent={agent}
          provider={provider}
          sessionId={sessionId}
          sessionKey={sessionKey}
          caps={caps}
          capsError={capsError}
          capsChecking={capsChecking}
          about={about.data}
          accessory={<ModeBar agent={agent} seenModel={seenModel} efforts={efforts} models={models} permissions={permissions} choice={fitted} onChange={(next) => void pick(next)} />}
          onRecheck={recheckCaps}
          onStop={caps?.canInterrupt && !stopOutdated ? stop : undefined}
          onSend={send}
        />
      </View>
      {quota.modal}
    </KeyboardAvoidingView>
  );
}

const styles = StyleSheet.create({
  screen: { flex: 1 },
  headerActions: { flexDirection: "row", alignItems: "center", gap: 4 },
  column: { width: "100%", maxWidth: SESSION_MAX_WIDTH, alignSelf: "center" },
  body: { flex: 1, width: "100%", maxWidth: SESSION_MAX_WIDTH, alignSelf: "center" },
  listPane: { flex: 1, minHeight: 0 },
  list: { paddingVertical: 12 },
  earlier: { alignItems: "center", justifyContent: "center", minHeight: 44, paddingVertical: 12 },
  earlierText: { fontSize: 14, lineHeight: 20, fontWeight: "600" },
  earlierNotice: { alignItems: "center", justifyContent: "center", paddingHorizontal: 20, paddingVertical: 14 },
  earlierNoticeText: { fontSize: 12.5, lineHeight: 18, textAlign: "center" },
});
