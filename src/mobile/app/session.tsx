import { router, useLocalSearchParams } from "expo-router";
import { useEffect, useState } from "react";
import { ActivityIndicator, FlatList, KeyboardAvoidingView, Platform, Pressable, StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { connection, errorCode } from "../src/core/connection.ts";
import { errorKey, useConnection } from "../src/core/useConnection.ts";
import { useText } from "../src/i18n/useText.ts";
import { useTheme } from "../src/theme/useTheme.ts";
import { lightMood, providerName } from "../src/ui/agents.ts";
import { Icon } from "../src/ui/Icon.tsx";
import { Jellyfish } from "../src/ui/jelly/Jellyfish.tsx";
import { Composer } from "../src/ui/session/Composer.tsx";
import { MessageView, type Message } from "../src/ui/session/MessageView.tsx";

type Params = { provider: string; sessionId: string; title?: string; light?: string };
type Tail = { messages: Message[]; nextCursor: string | null; hasMore: boolean };
type Caps = { canSendPrompt: boolean; needsUnlock: boolean };
type Sent = { accepted: boolean; errorCode?: string; message?: string };
type Appended = { provider: string; sessionId: string; messages: Message[] };

function merge(current: Message[] | null, incoming: Message[]): Message[] {
  const byId = new Map((current ?? []).map((message) => [message.id, message]));
  for (const message of incoming) byId.set(message.id, message);
  return [...byId.values()].sort((a, b) => a.seq - b.seq);
}

export default function SessionScreen() {
  const palette = useTheme();
  const t = useText();
  const insets = useSafeAreaInsets();
  const { provider, sessionId, title, light } = useLocalSearchParams<Params>();
  const online = useConnection().state === "online";
  const [messages, setMessages] = useState<Message[] | null>(null);
  const [caps, setCaps] = useState<Caps | null>(null);
  const [problem, setProblem] = useState<string | null>(null);

  useEffect(() => {
    const client = connection.rpc;
    if (!online || !client) return undefined;
    let alive = true;
    const ref = { provider, sessionId };
    const off = client.on("transcript.appended", (data) => {
      const event = data as Appended;
      if (event.provider === provider && event.sessionId === sessionId) setMessages((current) => merge(current, event.messages));
    });
    void (async () => {
      try {
        const tail = await client.request<Tail>("transcript.tail", { ...ref, limit: 80 });
        if (!alive) return;
        setMessages((current) => merge(current, tail.messages));
        setProblem(null);
        await client.request("transcript.subscribe", tail.nextCursor ? { ...ref, cursor: tail.nextCursor } : ref);
      } catch (failure) {
        if (!alive) return;
        setProblem(errorCode(failure));
        setMessages((current) => current ?? []);
      }
    })();
    client
      .request<Caps>("control.capabilities", ref)
      .then((result) => alive && setCaps(result))
      .catch(() => alive && setCaps(null));
    return () => {
      alive = false;
      off();
      void client.request("transcript.unsubscribe", ref).catch(() => undefined);
    };
  }, [online, provider, sessionId]);

  const send = async (text: string): Promise<string | null> => {
    const client = connection.rpc;
    if (!client) return t("pairedOffline");
    try {
      const result = await client.request<Sent>("control.sendPrompt", { provider, sessionId, text });
      return result.accepted ? null : result.message || t("sessionSendFailed");
    } catch (failure) {
      const key = errorKey(errorCode(failure));
      return key && key !== "errFAILED" ? t(key) : t("sessionSendFailed");
    }
  };

  const disabledText = !online ? t("pairedOffline") : caps && !caps.canSendPrompt ? t("sessionCannotReply") : caps?.needsUnlock ? t("sessionNeedsUnlock") : null;
  const agent = providerName(provider);

  return (
    <KeyboardAvoidingView behavior={Platform.OS === "ios" ? "padding" : undefined} style={[styles.screen, { backgroundColor: palette.background }]}>
      <View style={[styles.head, { paddingTop: insets.top + 6, borderBottomColor: palette.border }]}>
        <Pressable accessibilityRole="button" accessibilityLabel={t("sessionBack")} hitSlop={10} onPress={() => router.back()} style={styles.back}>
          <Icon name="left" size={24} color={palette.text} />
        </Pressable>
        <Jellyfish mood={lightMood(light ?? "")} height={24} light={palette.scheme === "light"} still />
        <View style={styles.headText}>
          <Text numberOfLines={1} style={[styles.title, { color: palette.text }]}>
            {title || t("sessionsUntitled")}
          </Text>
          <Text numberOfLines={1} style={[styles.sub, { color: palette.textMuted }]}>
            {agent}
          </Text>
        </View>
      </View>
      {messages === null ? (
        <View style={styles.center}>{online ? <ActivityIndicator color={palette.textMuted} /> : <Text style={{ color: palette.textMuted }}>{t("pairedOffline")}</Text>}</View>
      ) : (
        <FlatList
          inverted
          data={[...messages].reverse()}
          keyExtractor={(item) => item.id}
          renderItem={({ item }) => <MessageView message={item} />}
          contentContainerStyle={styles.list}
          ListEmptyComponent={<Text style={[styles.empty, { color: palette.textMuted }]}>{problem ? t(errorKey(problem) ?? "errFAILED") : t("sessionEmpty")}</Text>}
        />
      )}
      <Composer placeholder={t("sessionReplyTo", { agent })} disabledText={disabledText} onSend={send} />
    </KeyboardAvoidingView>
  );
}

const styles = StyleSheet.create({
  screen: { flex: 1 },
  head: { flexDirection: "row", alignItems: "center", gap: 10, paddingHorizontal: 12, paddingBottom: 10, borderBottomWidth: StyleSheet.hairlineWidth },
  back: { width: 32, height: 32, alignItems: "center", justifyContent: "center" },
  headText: { flex: 1, minWidth: 0 },
  title: { fontSize: 16, fontWeight: "700" },
  sub: { fontSize: 12, marginTop: 1 },
  center: { flex: 1, alignItems: "center", justifyContent: "center" },
  list: { paddingVertical: 12 },
  empty: { fontSize: 14, textAlign: "center", padding: 32, transform: [{ scaleY: -1 }] },
});
