import { Redirect, router } from "expo-router";
import { useState } from "react";
import { ActivityIndicator, Alert, KeyboardAvoidingView, Linking, Pressable, ScrollView, StyleSheet, Text, TextInput, View } from "react-native";
import { connection } from "../src/core/connection.ts";
import { normalizeRelayUrl, relayRoom } from "../src/core/selfHost.ts";
import { useConnection } from "../src/core/useConnection.ts";
import { useText } from "../src/i18n/useText.ts";
import { font, radius, space } from "../src/theme/tokens.ts";
import { useTheme } from "../src/theme/useTheme.ts";
import { Screen } from "../src/ui/Screen.tsx";
import { useScreenGuard } from "../src/ui/useScreenGuard.ts";
import { SELF_HOST_GUIDE_URL } from "../src/ui/settings/aboutLinks.ts";

export default function SelfHostScreen() {
  useScreenGuard();
  const palette = useTheme();
  const t = useText();
  const snap = useConnection();
  const [url, setUrl] = useState(snap.linkSettings.relayUrl);
  const [code, setCode] = useState(snap.linkSettings.accessCode);
  const [problem, setProblem] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const noRoom = Boolean(snap.paired) && !relayRoom(snap.paired?.endpoints);
  const normalized = normalizeRelayUrl(url);

  const save = async () => {
    if (!normalized) {
      setProblem(t("selfHostBadUrl"));
      return;
    }
    setSaving(true);
    await connection.setLinkSettings({ mode: "selfHost", relayUrl: normalized, accessCode: code });
    setSaving(false);
    router.back();
  };

  const field = [styles.input, { color: palette.text, backgroundColor: palette.surface, borderColor: palette.border }];
  const openGuide = () => {
    void Linking.openURL(SELF_HOST_GUIDE_URL).catch(() => Alert.alert(t("selfHostGuideFailed", { url: SELF_HOST_GUIDE_URL })));
  };
  if (snap.demo) return <Redirect href="/" />;
  return (
    <Screen title={t("modeSelfHost")} onBack={() => router.back()}>
      <KeyboardAvoidingView behavior="padding" style={styles.fill}>
        <ScrollView contentContainerStyle={styles.content} keyboardShouldPersistTaps="handled">
          <Text style={[styles.help, { color: palette.textMuted }]}>{t("selfHostHelp")}</Text>
          <Pressable accessibilityRole="link" accessibilityLabel={t("selfHostGuide")} onPress={openGuide} style={[styles.guide, { backgroundColor: palette.surface, borderColor: palette.border }]}>
            <Text style={{ color: palette.text, fontSize: font.body, fontWeight: "600" }}>{t("selfHostGuide")}</Text>
          </Pressable>
          <Text style={[styles.label, { color: palette.textMuted }]}>{t("selfHostUrl")}</Text>
          <TextInput
            value={url}
            onChangeText={(value) => {
              setUrl(value);
              setProblem(null);
            }}
            placeholder="relay.example.com"
            placeholderTextColor={palette.subtle}
            autoCapitalize="none"
            autoCorrect={false}
            keyboardType="url"
            style={field}
          />
          {normalized && normalized !== url.trim() ? <Text style={[styles.note, { color: palette.textMuted }]}>{t("selfHostWillUse", { url: normalized })}</Text> : null}
          <Text style={[styles.label, { color: palette.textMuted }]}>{t("selfHostCode")}</Text>
          <TextInput value={code} onChangeText={setCode} placeholder={t("selfHostCodePlaceholder")} placeholderTextColor={palette.subtle} autoCapitalize="none" autoCorrect={false} secureTextEntry style={field} />
          {noRoom ? <Text style={[styles.note, { color: palette.wait }]}>{t("selfHostNoRoom")}</Text> : null}
          {problem ? <Text style={[styles.note, { color: palette.danger }]}>{problem}</Text> : null}
          <Pressable accessibilityRole="button" accessibilityLabel={t("selfHostSave")} disabled={saving || !url.trim()} onPress={save} style={[styles.save, { backgroundColor: palette.ink, opacity: saving || !url.trim() ? 0.4 : 1 }]}>
            {saving ? <ActivityIndicator color={palette.onInk} /> : <Text style={[styles.saveText, { color: palette.onInk }]}>{t("selfHostSave")}</Text>}
          </Pressable>
          {snap.linkSettings.mode === "selfHost" ? (
            <View style={styles.center}>
              <Pressable accessibilityRole="button" accessibilityLabel={t("selfHostStop")} onPress={() => void connection.setLinkSettings({ ...snap.linkSettings, mode: "auto" }).then(() => router.back())} style={styles.stopButton}>
                <Text style={{ color: palette.danger, fontSize: font.body }}>{t("selfHostStop")}</Text>
              </Pressable>
            </View>
          ) : null}
        </ScrollView>
      </KeyboardAvoidingView>
    </Screen>
  );
}

const styles = StyleSheet.create({
  fill: { flex: 1 },
  content: { padding: space.lg, paddingTop: space.sm, gap: space.sm },
  help: { fontSize: font.caption, lineHeight: 19, marginBottom: space.sm },
  guide: { minHeight: 48, borderRadius: radius.md, borderWidth: StyleSheet.hairlineWidth, alignItems: "center", justifyContent: "center", paddingHorizontal: space.lg },
  label: { fontSize: font.caption, fontWeight: "600", marginTop: space.sm },
  input: { minHeight: 48, paddingVertical: 10, borderRadius: radius.md, borderWidth: StyleSheet.hairlineWidth, paddingHorizontal: space.lg, fontSize: font.body },
  note: { fontSize: font.caption, lineHeight: 18 },
  save: { minHeight: 50, paddingVertical: 12, paddingHorizontal: 16, borderRadius: 25, alignItems: "center", justifyContent: "center", marginTop: space.lg },
  saveText: { fontSize: font.body, fontWeight: "700" },
  center: { alignItems: "center", marginTop: space.md },
  stopButton: { minHeight: 44, paddingHorizontal: space.md, alignItems: "center", justifyContent: "center" },
});
