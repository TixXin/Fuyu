import { router, useLocalSearchParams } from "expo-router";
import { useEffect, useMemo, useState } from "react";
import { ActivityIndicator, FlatList, KeyboardAvoidingView, Platform, Pressable, StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { connection, errorCode } from "../src/core/connection.ts";
import { effortChoices, fitChoice, modelChoices, promptParams, rememberChoice, rememberedChoice, type PromptCaps, type PromptChoice } from "../src/core/promptOptions.ts";
import { errorKey, useConnection } from "../src/core/useConnection.ts";
import { useText } from "../src/i18n/useText.ts";
import { useTheme } from "../src/theme/useTheme.ts";
import { lightMood, providerName } from "../src/ui/agents.ts";
import { Icon } from "../src/ui/Icon.tsx";
import { Jellyfish } from "../src/ui/jelly/Jellyfish.tsx";
import { Composer } from "../src/ui/session/Composer.tsx";
import { MessageView } from "../src/ui/session/MessageView.tsx";
import { RunOptions } from "../src/ui/session/RunOptions.tsx";
import { useTranscript } from "../src/ui/session/useTranscript.ts";

type Params = { provider: string; sessionId: string; title?: string; light?: string };
type Caps = PromptCaps & { canSendPrompt: boolean; needsUnlock: boolean };
type Sent = { accepted: boolean; errorCode?: string; message?: string };

export default function SessionScreen() {
  const palette = useTheme();
  const t = useText();
  const insets = useSafeAreaInsets();
  const { provider, sessionId, title, light } = useLocalSearchParams<Params>();
  const online = useConnection().state === "online";
  const { messages, problem, canLoadEarlier, loadingEarlier, loadEarlier } = useTranscript(provider, sessionId, online);
  const [caps, setCaps] = useState<Caps | null>(null);
  const [choice, setChoice] = useState<PromptChoice>(() => rememberedChoice(provider, sessionId));
  const efforts = useMemo(() => effortChoices(caps), [caps]);
  const models = useMemo(() => modelChoices(caps, (messages ?? []).map((item) => item.model)), [caps, messages]);
  const fitted = fitChoice(choice, efforts, models);
  const pick = (next: PromptChoice) => {
    setChoice(next);
    rememberChoice(provider, sessionId, next);
  };

  useEffect(() => {
    const client = connection.rpc;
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
  }, [online, provider, sessionId]);

  const send = async (text: string): Promise<string | null> => {
    const client = connection.rpc;
    if (!client) return t("pairedOffline");
    try {
      const result = await client.request<Sent>("control.sendPrompt", promptParams({ provider, sessionId }, text, fitted));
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
          ListFooterComponent={
            canLoadEarlier ? (
              <Pressable accessibilityRole="button" disabled={loadingEarlier} onPress={loadEarlier} style={styles.earlier}>
                {loadingEarlier ? <ActivityIndicator color={palette.textMuted} /> : <Text style={[styles.earlierText, { color: palette.accent }]}>{t("sessionLoadEarlier")}</Text>}
              </Pressable>
            ) : undefined
          }
          ListEmptyComponent={<Text style={[styles.empty, { color: palette.textMuted }]}>{problem ? t(errorKey(problem) ?? "errFAILED") : t("sessionEmpty")}</Text>}
        />
      )}
      <Composer
        placeholder={t("sessionReplyTo", { agent })}
        disabledText={disabledText}
        accessory={<RunOptions efforts={efforts} models={models} choice={fitted} onChange={pick} />}
        onSend={send}
      />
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
  earlier: { alignItems: "center", paddingVertical: 14 },
  earlierText: { fontSize: 14, fontWeight: "600" },
  empty: { fontSize: 14, textAlign: "center", padding: 32, transform: [{ scaleY: -1 }] },
});
