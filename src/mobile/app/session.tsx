import { router, useLocalSearchParams } from "expo-router";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ActivityIndicator, FlatList, Keyboard, KeyboardAvoidingView, Pressable, StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { computerOf, connection, errorCode } from "../src/core/connection.ts";
import { effortChoices, fitChoice, modelChoices, permissionChoices, promptParams, rememberChoice, rememberedChoice, type PromptCaps, type PromptChoice } from "../src/core/promptOptions.ts";
import { sendQueue, useSessionQueue } from "../src/core/sendQueue.ts";
import { supportsEarlierPaging } from "../src/core/transcriptSync.ts";
import { errorKey, useConnection } from "../src/core/useConnection.ts";
import { useRpc } from "../src/core/useRpc.ts";
import { useText } from "../src/i18n/useText.ts";
import { useTheme } from "../src/theme/useTheme.ts";
import { lightMood, providerName } from "../src/ui/agents.ts";
import { useApprovals } from "../src/ui/approvals/useApprovals.ts";
import { FONT_SCALE_CAPSULE, FONT_SCALE_TITLE } from "../src/ui/fontScale.ts";
import { Icon } from "../src/ui/Icon.tsx";
import { Jellyfish } from "../src/ui/jelly/Jellyfish.tsx";
import { SESSION_MAX_WIDTH } from "../src/ui/layout.ts";
import { useLoadingTimeout } from "../src/ui/StateNotice.tsx";
import { useReducedMotion } from "../src/ui/useReducedMotion.ts";
import { Composer } from "../src/ui/session/Composer.tsx";
import { ConnectionBanner } from "../src/ui/session/ConnectionBanner.tsx";
import { JumpToLatest } from "../src/ui/session/JumpToLatest.tsx";
import { ChangesCard } from "../src/ui/session/ChangesCard.tsx";
import { MessageView } from "../src/ui/session/MessageView.tsx";
import { ModeBar } from "../src/ui/session/ModeBar.tsx";
import { OutboxList } from "../src/ui/session/OutboxList.tsx";
import { pairTools } from "../src/ui/session/pairTools.ts";
import { PinnedApprovalsTray } from "../src/ui/session/PinnedApprovalsTray.tsx";
import { SessionBodyNotice } from "../src/ui/session/SessionBodyNotice.tsx";
import {
  formatSessionSubtitle,
  isOutdatedMethodError,
  latestMessageSeq,
  resolveEarlierFooterState,
  resolveSessionBodyState,
  resolveSessionTitle,
  shouldHideStopForOldDesktop,
} from "../src/ui/session/sessionControl.ts";
import {
  filterMessagesForViewport,
  selectStreamDraftForViewport,
  selectWorkingForViewport,
} from "../src/ui/session/sessionScroll.ts";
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

type Params = { desktopId?: string; provider: string; sessionId: string; title?: string; light?: string; cwd?: string };
type Caps = PromptCaps & { canSendPrompt: boolean; needsUnlock: boolean; canInterrupt?: boolean };

const EMPTY_STREAMED_IDS: ReadonlySet<string> = new Set();
const NOOP = () => undefined;

const EMPTY_TRANSCRIPT: Transcript = {
  messages: null,
  problem: null,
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
  const { messages, problem, canLoadEarlier, earlierLimited, loadingEarlier, loadEarlier, streamDraft, streamedIds, clearStreamDraft } = useTranscript(
    desktopId,
    provider,
    sessionId,
    online,
    pagedHistory,
  );
  useEffect(() => {
    onSync({ messages, problem, canLoadEarlier, earlierLimited, loadingEarlier, loadEarlier, streamDraft, streamedIds, clearStreamDraft });
  }, [messages, problem, canLoadEarlier, earlierLimited, loadingEarlier, loadEarlier, streamDraft, streamedIds, clearStreamDraft, onSync]);
  return null;
}

export default function SessionScreen() {
  const palette = useTheme();
  const t = useText();
  const insets = useSafeAreaInsets();
  const params = useLocalSearchParams<Params>();
  const { provider, sessionId, title, light } = params;
  const snap = useConnection();
  const computer = computerOf(snap, params.desktopId);
  const desktopId = computer?.id ?? null;
  const link = computer?.state ?? "offline";
  const linkKind = computer?.link ?? null;
  const online = link === "online";
  const sessionKey = `${desktopId ?? ""}:${provider}:${sessionId}`;
  const [retryNonce, setRetryNonce] = useState(0);
  const [transcript, setTranscript] = useState<Transcript>(EMPTY_TRANSCRIPT);
  const about = useRpc<{ methods?: string[]; features?: string[] }>("desktop.about", undefined, [], online, desktopId);
  const canFetchFull = supportsToolOutputMethod(about.data);
  const { messages, problem, canLoadEarlier, earlierLimited, loadingEarlier, loadEarlier, streamDraft, streamedIds, clearStreamDraft } = transcript;
  const earlierFooter = resolveEarlierFooterState({ canLoadEarlier, loadingEarlier, earlierLimited });
  const [caps, setCaps] = useState<Caps | null>(null);
  const [choice, setChoice] = useState<PromptChoice>(() => rememberedChoice(provider, sessionId));
  const efforts = useMemo(() => effortChoices(caps), [caps]);
  const models = useMemo(() => modelChoices(caps, (messages ?? []).map((item) => item.model)), [caps, messages]);
  const permissions = useMemo(() => permissionChoices(caps), [caps]);
  const seenModel = useMemo(() => [...(messages ?? [])].reverse().find((item) => item.model)?.model, [messages]);
  const fitted = fitChoice(choice, efforts, models, permissions);
  const live = useSessionLive(desktopId, provider, sessionId, light);
  const { approvals, deciding, decide } = useApprovals();
  const pinned = useMemo(
    () => approvals.filter((item) => item.desktopId === desktopId && item.sessionId === sessionId),
    [approvals, desktopId, sessionId],
  );
  const approvalKeys = useMemo(() => pinned.map((item) => item.key), [pinned]);
  const [bodyHeight, setBodyHeight] = useState(0);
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
    () => (viewMessages ? buildTurns(pairTools(viewMessages), viewWorking, viewStreamDraft).reverse() : []),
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
    hasLiveOverlay: Boolean(streamDraft || live.working || pinned.length),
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
  const pick = (next: PromptChoice) => {
    setChoice(next);
    rememberChoice(provider, sessionId, next);
  };

  useEffect(() => {
    const client = connection.rpcFor(desktopId);
    if (!online || !client) return undefined;
    let alive = true;
    const ref = { provider, sessionId };
    client
      .request<Caps>("control.capabilities", ref)
      .then((result) => alive && setCaps(result))
      .catch(() => alive && setCaps(null));
    return () => {
      alive = false;
    };
  }, [online, desktopId, provider, sessionId, live.working]);

  const queued = useSessionQueue(desktopId ?? "", provider, sessionId);
  const send = async (text: string): Promise<string | null> => {
    if (!desktopId) return t("pairedOffline");
    await sendQueue.submit({ desktopId, provider, sessionId }, promptParams({ provider, sessionId }, text, fitted));
    if (pinned.length > 0) Keyboard.dismiss();
    scroll.jumpToLatest();
    return null;
  };

  const stop = async (): Promise<string | null> => {
    const client = connection.rpcFor(desktopId);
    if (!online || !client) return t("pairedOffline");
    try {
      const answer = await client.request<{ stopped?: boolean; message?: string }>("control.interrupt", { provider, sessionId });
      return answer?.stopped ? null : answer?.message || t("composerStopFailed");
    } catch (failure) {
      if (isOutdatedMethodError(failure)) return t("composerStopOldDesktop");
      const key = errorKey(errorCode(failure));
      return key ? t(key) : t("composerStopFailed");
    }
  };

  const sessionTitle = resolveSessionTitle(title, live.title, t("sessionsUntitled"));
  const disabledText = caps && !caps.canSendPrompt && !live.working ? t("sessionCannotReply") : online && caps?.needsUnlock ? t("sessionNeedsUnlock") : null;
  const agent = providerName(provider);
  const stopOutdated = shouldHideStopForOldDesktop({ online, working: live.working, canInterrupt: Boolean(caps?.canInterrupt), about: about.data });
  const subtitle = formatSessionSubtitle({
    agent,
    cwd: live.cwd ?? params.cwd,
    remoteHost: live.remoteHost,
    computerName: computer?.paired.desktop.name || t("settingsComputer"),
    showComputer: snap.computers.length > 1 && Boolean(computer),
  });
  const composerHint = !online ? t("outboxOfflineHint") : stopOutdated ? t("composerStopOldDesktop") : null;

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
      <View style={[styles.headWrap, { paddingTop: insets.top + 4, borderBottomColor: palette.border }]}>
        <View style={styles.head}>
          <Pressable accessibilityRole="button" accessibilityLabel={t("sessionBack")} onPress={() => router.back()} style={styles.back}>
            <Icon name="left" size={24} color={palette.text} />
          </Pressable>
          <Jellyfish mood={lightMood(live.light ?? "")} height={24} light={palette.scheme === "light"} still />
          <View style={styles.headText}>
            <Text accessibilityRole="header" numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_TITLE} style={[styles.title, { color: palette.text }]}>
              {sessionTitle}
            </Text>
            <Text numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.sub, { color: palette.textMuted }]}>
              {subtitle}
            </Text>
          </View>
        </View>
      </View>
      <View style={styles.body} onLayout={(event) => setBodyHeight(event.nativeEvent.layout.height)}>
        {bodyState !== "ready" ? (
          <SessionBodyNotice
            state={bodyState}
            problem={problem}
            onRetry={retryTranscript}
            onReconnect={() => void connection.reconnect(desktopId ?? undefined)}
          />
        ) : (
          <>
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
                  maintainVisibleContentPosition={scroll.maintainVisibleContentPosition}
                  renderItem={({ item }) =>
                    item.kind === "work" ? (
                      <WorkGroupCard group={item} />
                    ) : item.kind === "changes" ? (
                      <ChangesCard files={item.files} />
                    ) : item.kind === "stream" ? (
                      <StreamingBubble key={item.draft.streamId} draft={item.draft} paused={Boolean(scroll.frozen)} />
                    ) : (
                      <MessageView
                        message={item.message}
                        fresh={item.message.role !== "user" && item.message.seq > (firstSeq.current ?? Infinity) && !streamedIds.has(item.message.id)}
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
                    live.working && !hasVisibleStream ? (
                      <View onLayout={scroll.onHeaderLayout}>
                        <WorkingStatusRow working={live.working} messages={messages ?? []} turnStartedAt={live.turnStartedAt} hasStreamDraft={false} />
                      </View>
                    ) : undefined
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
              <ConnectionBanner state={link} desktopId={desktopId} />
            </View>
            <PinnedApprovalsTray
              sessionKey={sessionKey}
              items={pinned}
              computerLabel={computer?.paired.desktop.name || t("settingsComputer")}
              sessionTitle={sessionTitle}
              deciding={deciding}
              online={online}
              bodyHeight={bodyHeight}
              onDecide={(item, decision, options) => void decide(item, decision, options)}
            />
          </>
        )}
      </View>
      <View style={styles.column}><OutboxList entries={queued} online={online} /></View>
      <View onLayout={scroll.onComposerLayout} style={styles.column}>
        <Composer
          placeholder={t("sessionReplyTo", { agent })}
          disabledText={disabledText}
          hint={composerHint}
          accessory={<ModeBar agent={agent} seenModel={seenModel} efforts={efforts} models={models} permissions={permissions} choice={fitted} onChange={pick} />}
          working={live.working}
          online={online}
          sessionKey={sessionKey}
          onStop={caps?.canInterrupt && !stopOutdated ? stop : undefined}
          onSend={send}
        />
      </View>
    </KeyboardAvoidingView>
  );
}

const styles = StyleSheet.create({
  screen: { flex: 1 },
  column: { width: "100%", maxWidth: SESSION_MAX_WIDTH, alignSelf: "center" },
  body: { flex: 1, width: "100%", maxWidth: SESSION_MAX_WIDTH, alignSelf: "center" },
  listPane: { flex: 1, minHeight: 120 },
  headWrap: { borderBottomWidth: StyleSheet.hairlineWidth },
  head: { flexDirection: "row", alignItems: "center", gap: 10, paddingHorizontal: 12, paddingBottom: 8, width: "100%", maxWidth: SESSION_MAX_WIDTH, alignSelf: "center" },
  back: { minWidth: 44, minHeight: 44, alignItems: "center", justifyContent: "center" },
  headText: { flex: 1, minWidth: 0 },
  title: { fontSize: 16, fontWeight: "700" },
  sub: { fontSize: 12, marginTop: 1 },
  list: { paddingVertical: 12 },
  earlier: { alignItems: "center", justifyContent: "center", minHeight: 44, paddingVertical: 12 },
  earlierText: { fontSize: 14, lineHeight: 20, fontWeight: "600" },
  earlierNotice: { alignItems: "center", justifyContent: "center", paddingHorizontal: 20, paddingVertical: 14 },
  earlierNoticeText: { fontSize: 12.5, lineHeight: 18, textAlign: "center" },
});
