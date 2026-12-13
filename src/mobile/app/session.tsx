import { router, useLocalSearchParams } from "expo-router";
import { useEffect, useMemo, useRef, useState } from "react";
import { ActivityIndicator, FlatList, KeyboardAvoidingView, Pressable, StyleSheet, Text, View, type NativeScrollEvent, type NativeSyntheticEvent } from "react-native";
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
import { ApprovalCard } from "../src/ui/approvals/ApprovalCard.tsx";
import { useApprovals } from "../src/ui/approvals/useApprovals.ts";
import { Icon } from "../src/ui/Icon.tsx";
import { Jellyfish } from "../src/ui/jelly/Jellyfish.tsx";
import { Composer } from "../src/ui/session/Composer.tsx";
import { ConnectionBanner } from "../src/ui/session/ConnectionBanner.tsx";
import { JumpToLatest } from "../src/ui/session/JumpToLatest.tsx";
import { ChangesCard } from "../src/ui/session/ChangesCard.tsx";
import { MessageView } from "../src/ui/session/MessageView.tsx";
import { ModeBar } from "../src/ui/session/ModeBar.tsx";
import { OutboxList } from "../src/ui/session/OutboxList.tsx";
import { pairTools } from "../src/ui/session/pairTools.ts";
import { formatSessionSubtitle, isOutdatedMethodError, shouldHideStopForOldDesktop } from "../src/ui/session/sessionControl.ts";
import { StreamingBubble } from "../src/ui/session/StreamingBubble.tsx";
import { supportsToolOutputMethod } from "../src/ui/session/toolOutput.ts";
import { shouldDropStaleDraft, STREAM_STALE_MS } from "../src/ui/session/transcriptStream.ts";
import { buildTurns, type TurnRow } from "../src/ui/session/turns.ts";
import { useSessionLive } from "../src/ui/session/useSessionLive.ts";
import { ToolOutputProvider } from "../src/ui/session/useToolOutput.tsx";
import { useTranscript } from "../src/ui/session/useTranscript.ts";
import { WorkGroupCard } from "../src/ui/session/WorkGroupCard.tsx";
import { WorkingStatusRow } from "../src/ui/session/WorkingStatusRow.tsx";

type Params = { desktopId?: string; provider: string; sessionId: string; title?: string; light?: string; cwd?: string };
type Caps = PromptCaps & { canSendPrompt: boolean; needsUnlock: boolean; canInterrupt?: boolean };
type ControlAnswer = { accepted?: boolean; errorCode?: string; message?: string };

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
  const about = useRpc<{ methods?: string[]; features?: string[] }>("desktop.about", undefined, [], online, desktopId);
  const canFetchFull = supportsToolOutputMethod(about.data);
  const { messages, problem, canLoadEarlier, loadingEarlier, loadEarlier, streamDraft, streamedIds, clearStreamDraft } = useTranscript(desktopId, provider, sessionId, online, supportsEarlierPaging(about.data));
  const [caps, setCaps] = useState<Caps | null>(null);
  const [choice, setChoice] = useState<PromptChoice>(() => rememberedChoice(provider, sessionId));
  const efforts = useMemo(() => effortChoices(caps), [caps]);
  const models = useMemo(() => modelChoices(caps, (messages ?? []).map((item) => item.model)), [caps, messages]);
  const permissions = useMemo(() => permissionChoices(caps), [caps]);
  const seenModel = useMemo(() => [...(messages ?? [])].reverse().find((item) => item.model)?.model, [messages]);
  const fitted = fitChoice(choice, efforts, models, permissions);
  const live = useSessionLive(desktopId, provider, sessionId, light);
  const { approvals, deciding, decide } = useApprovals();
  const pinned = approvals.filter((item) => item.desktopId === desktopId && item.sessionId === sessionId);
  const rows = useMemo(() => (messages ? buildTurns(pairTools(messages), live.working).reverse() : []), [messages, live.working]);
  const firstSeq = useRef<number | null>(null);
  useEffect(() => {
    firstSeq.current = null;
  }, [desktopId, provider, sessionId]);
  if (firstSeq.current === null && messages !== null) firstSeq.current = messages.reduce((top, item) => Math.max(top, item.seq), 0);
  const listRef = useRef<FlatList<TurnRow>>(null);
  const [away, setAway] = useState(false);
  const [fresh, setFresh] = useState(false);
  const count = messages?.length ?? 0;
  const seenCount = useRef(count);
  useEffect(() => {
    if (count > seenCount.current && away) setFresh(true);
    seenCount.current = count;
  }, [count, away]);
  const streamId = streamDraft?.streamId ?? null;
  useEffect(() => {
    if (streamId && away) setFresh(true);
  }, [streamId, away]);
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
  const onScroll = (event: NativeSyntheticEvent<NativeScrollEvent>) => {
    const far = event.nativeEvent.contentOffset.y > JUMP_AFTER;
    if (far !== away) setAway(far);
    if (!far) setFresh(false);
  };
  const jump = () => {
    listRef.current?.scrollToOffset({ offset: 0, animated: true });
    setFresh(false);
  };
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

  const disabledText = caps && !caps.canSendPrompt && !live.working ? t("sessionCannotReply") : online && caps?.needsUnlock ? t("sessionNeedsUnlock") : null;
  const agent = providerName(provider);
  const sessionKey = `${desktopId ?? ""}:${provider}:${sessionId}`;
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
      <View style={[styles.head, { paddingTop: insets.top + 6, borderBottomColor: palette.border }]}>
        <Pressable accessibilityRole="button" accessibilityLabel={t("sessionBack")} hitSlop={10} onPress={() => router.back()} style={styles.back}>
          <Icon name="left" size={24} color={palette.text} />
        </Pressable>
        <Jellyfish mood={lightMood(live.light ?? "")} height={24} light={palette.scheme === "light"} still />
        <View style={styles.headText}>
          <Text numberOfLines={1} style={[styles.title, { color: palette.text }]}>
            {title || t("sessionsUntitled")}
          </Text>
          <Text numberOfLines={1} style={[styles.sub, { color: palette.textMuted }]}>
            {subtitle}
          </Text>
        </View>
      </View>
      <View style={styles.body}>
        {messages === null ? (
          <View style={styles.center}>{online ? <ActivityIndicator color={palette.textMuted} /> : <Text style={{ color: palette.textMuted }}>{t("pairedOffline")}</Text>}</View>
        ) : (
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
              maintainVisibleContentPosition={{ minIndexForVisible: 0 }}
              renderItem={({ item }) =>
                item.kind === "work" ? (
                  <WorkGroupCard group={item} />
                ) : item.kind === "changes" ? (
                  <ChangesCard files={item.files} />
                ) : (
                  <MessageView
                    message={item.message}
                    fresh={item.message.role !== "user" && item.message.seq > (firstSeq.current ?? Infinity) && !streamedIds.has(item.message.id)}
                  />
                )
              }
              contentContainerStyle={styles.list}
              onScroll={onScroll}
              scrollEventThrottle={100}
              ListHeaderComponent={
                streamDraft || live.working || pinned.length ? (
                  <View>
                    {streamDraft ? (
                      <StreamingBubble key={streamDraft.streamId} draft={streamDraft} />
                    ) : (
                      <WorkingStatusRow working={live.working} messages={messages} turnStartedAt={live.turnStartedAt} hasStreamDraft={false} />
                    )}
                    {pinned.length ? (
                      <View style={styles.pinned}>
                        {pinned.map((item) => (
                          <ApprovalCard
                            key={item.key}
                            item={item}
                            computerLabel={computer?.paired.desktop.name || t("settingsComputer")}
                            sessionTitle={title || t("sessionsUntitled")}
                            busy={deciding.has(item.key)}
                            disabled={!online}
                            onDecide={(decision, options) => void decide(item, decision, options)}
                          />
                        ))}
                      </View>
                    ) : null}
                  </View>
                ) : undefined
              }
              ListFooterComponent={
                canLoadEarlier ? (
                  <Pressable accessibilityRole="button" disabled={loadingEarlier} onPress={loadEarlier} style={styles.earlier}>
                    {loadingEarlier ? <ActivityIndicator color={palette.textMuted} /> : <Text style={[styles.earlierText, { color: palette.accent }]}>{t("sessionLoadEarlier")}</Text>}
                  </Pressable>
                ) : undefined
              }
              ListEmptyComponent={<Text style={[styles.empty, { color: palette.textMuted }]}>{problem ? t(errorKey(problem) ?? "errFAILED") : t("sessionEmpty")}</Text>}
            />
          </ToolOutputProvider>
        )}
        {away && messages !== null ? <JumpToLatest fresh={fresh} onPress={jump} /> : null}
        {messages === null ? null : <ConnectionBanner state={link} desktopId={desktopId} />}
      </View>
      <OutboxList entries={queued} online={online} />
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
    </KeyboardAvoidingView>
  );
}

const JUMP_AFTER = 300;

const styles = StyleSheet.create({
  screen: { flex: 1 },
  body: { flex: 1 },
  pinned: { paddingHorizontal: 14, paddingTop: 8, gap: 10 },
  head: { flexDirection: "row", alignItems: "center", gap: 10, paddingHorizontal: 12, paddingBottom: 10, borderBottomWidth: StyleSheet.hairlineWidth },
  back: { width: 32, height: 32, alignItems: "center", justifyContent: "center" },
  headText: { flex: 1, minWidth: 0 },
  title: { fontSize: 16, fontWeight: "700" },
  sub: { fontSize: 12, marginTop: 1 },
  center: { flex: 1, alignItems: "center", justifyContent: "center" },
  list: { paddingVertical: 12 },
  earlier: { alignItems: "center", paddingVertical: 14 },
  earlierText: { fontSize: 14, fontWeight: "600" },
  empty: { fontSize: 14, textAlign: "center", padding: 32, transform: [{ scaleY: -1 }] },
});
