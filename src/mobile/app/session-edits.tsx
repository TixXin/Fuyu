import { Redirect, router, useLocalSearchParams } from "expo-router";
import { useMemo, useState } from "react";
import { ActivityIndicator, FlatList, Platform, Pressable, StyleSheet, Text, View } from "react-native";
import { computerOf } from "../src/core/connection.ts";
import { normalizeSessionParams } from "../src/core/routeParams.ts";
import { useConnection } from "../src/core/useConnection.ts";
import { useText } from "../src/i18n/useText.ts";
import { radius } from "../src/theme/tokens.ts";
import { useTheme } from "../src/theme/useTheme.ts";
import { FONT_SCALE_CAPSULE, FONT_SCALE_CONTROL } from "../src/ui/fontScale.ts";
import { hapticTap } from "../src/ui/haptics.ts";
import { Icon } from "../src/ui/Icon.tsx";
import { SESSION_MAX_WIDTH, useLayoutMetrics } from "../src/ui/layout.ts";
import { Screen } from "../src/ui/Screen.tsx";
import { shownDir, shownName, shownPath, spokenRow } from "../src/ui/session/editsPath.ts";
import { SESSION_EDIT_FILE_ROUTE } from "../src/ui/session/editsRoutes.ts";
import { scopeSegmentColors } from "../src/ui/session/editsScopeStyle.ts";
import { useEditsTarget } from "../src/ui/session/editsStore.ts";
import { collectSessionEdits, SESSION_EDITS_ENABLED, defaultEditScope, EDIT_FILES_MAX, EDIT_PER_FILE_MAX, type EditedFile, type EditScope } from "../src/ui/session/sessionEdits.ts";

const MONO = Platform.select({ ios: "Menlo", default: "monospace" });

export default function SessionEditsScreen() {
  const palette = useTheme();
  const t = useText();
  const layout = useLayoutMetrics();
  const { desktopId: paramDesktopId, provider, sessionId } = normalizeSessionParams(useLocalSearchParams());
  const snap = useConnection();
  const { desktopId, snapshot } = useEditsTarget(paramDesktopId, computerOf(snap, paramDesktopId)?.id ?? null, provider, sessionId);
  const messages = snapshot?.messages ?? null;
  const last = useMemo(() => collectSessionEdits(messages, "last", false), [messages]);
  const all = useMemo(() => collectSessionEdits(messages, "all", false), [messages]);
  const [picked, setPicked] = useState<EditScope | null>(null);
  const scope = picked ?? defaultEditScope(last, all);

  if (!SESSION_EDITS_ENABLED || !provider || !sessionId) return <Redirect href="/" />;

  const shown = scope === "last" ? last : all;
  const earlierState = snapshot?.loadingEarlier ? "loading" : snapshot?.canLoadEarlier ? "button" : snapshot?.earlierLimited ? "old-desktop" : "none";

  const scopeButton = (value: EditScope, label: string, a11y: string) => {
    const on = scope === value;
    const look = scopeSegmentColors(palette, on);
    return (
      <Pressable
        key={value}
        accessibilityRole="button"
        accessibilityLabel={a11y}
        accessibilityState={{ selected: on }}
        onPress={() => {
          hapticTap();
          setPicked(value);
        }}
        style={({ pressed }) => [styles.scopeBtn, { backgroundColor: look.backgroundColor, borderColor: look.borderColor }, pressed && styles.pressed]}
      >
        <Text numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.scopeText, { color: look.color, fontWeight: look.fontWeight }]}>
          {label}
        </Text>
      </Pressable>
    );
  };

  const renderFile = ({ item }: { item: EditedFile }) => (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={`${t("editsFileRowA11y", { path: spokenRow(item.path, item.name, item.tag), edits: item.editCount, added: item.added, removed: item.removed })}${item.moreEdits ? `. ${t("editsRowMore", { count: EDIT_PER_FILE_MAX })}` : ""}`}
      onPress={() => {
        hapticTap();
        router.push({ pathname: SESSION_EDIT_FILE_ROUTE, params: { desktopId: desktopId ?? "", provider, sessionId, file: item.id, scope } });
      }}
      style={({ pressed }) => [styles.fileRow, { backgroundColor: palette.surface, borderColor: palette.border }, pressed && styles.pressed]}
    >
      <View style={styles.fileMain}>
        <Text numberOfLines={1} style={[styles.fileName, { color: palette.text }]}>
          {shownName(item.name, item.tag)}
        </Text>
        {item.movedFrom ? (
          <Text numberOfLines={1} ellipsizeMode="head" style={[styles.fileDir, { color: palette.wait }]}>
            {t("editsMovedFrom", { path: shownPath(item.movedFrom, item.movedFromTag) })}
          </Text>
        ) : null}
        {item.dir ? (
          <Text numberOfLines={1} ellipsizeMode="head" style={[styles.fileDir, { color: palette.textMuted }]}>
            {shownDir(item.dir)}
          </Text>
        ) : null}
        <View style={[styles.metaRow, layout.singleColumn ? styles.metaWrap : null]}>
          <Text style={styles.counts}>
            <Text style={{ color: palette.success }}>{`+${item.added}`}</Text>
            <Text style={{ color: palette.danger }}>{` −${item.removed}`}</Text>
          </Text>
          <Text maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.metaText, { color: palette.textMuted }]}>
            {t("editsFileCount", { count: item.editCount })}
          </Text>
          {item.moreEdits ? (
            <View style={[styles.tag, { backgroundColor: palette.group, borderColor: palette.border }]}>
              <Text maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.tagText, { color: palette.textMuted }]}>
                {t("editsRowMore", { count: EDIT_PER_FILE_MAX })}
              </Text>
            </View>
          ) : null}
          {item.truncated ? (
            <View style={[styles.tag, { backgroundColor: palette.group, borderColor: palette.border }]}>
              <Text maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.tagText, { color: palette.textMuted }]}>
                {t("editsTruncated")}
              </Text>
            </View>
          ) : null}
        </View>
      </View>
      <Icon name="right" size={18} color={palette.subtle} />
    </Pressable>
  );

  const earlier =
    earlierState === "button" || earlierState === "loading" ? (
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={earlierState === "loading" ? t("editsLoadingEarlier") : t("editsLoadEarlier")}
        accessibilityState={{ disabled: earlierState === "loading", busy: earlierState === "loading" }}
        disabled={earlierState === "loading"}
        onPress={() => {
          hapticTap();
          snapshot?.loadEarlier();
        }}
        style={({ pressed }) => [styles.earlierBtn, { backgroundColor: palette.fill, borderColor: palette.border }, pressed && styles.pressed]}
      >
        {earlierState === "loading" ? (
          <ActivityIndicator size="small" color={palette.text} />
        ) : (
          <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.earlierText, { color: palette.text }]}>
            {t("editsLoadEarlier")}
          </Text>
        )}
      </Pressable>
    ) : earlierState === "old-desktop" ? (
      <Text style={[styles.note, { color: palette.textMuted }]}>{t("sessionEarlierOldDesktop")}</Text>
    ) : null;

  const header = (
    <View style={styles.headWrap}>
      <View accessibilityRole="tablist" accessibilityLabel={t("editsScopeA11y")} style={styles.scopeRow}>
        {scopeButton("last", t("editsScopeLast"), t("editsScopeLastA11y"))}
        {scopeButton("all", t("editsScopeAll"), t("editsScopeAllA11y"))}
      </View>
      {shown.files.length > 0 ? (
        <Text style={[styles.summary, { color: palette.textMuted }]}>
          {t("editsSummary", { files: shown.files.length, edits: shown.editCount, added: shown.added, removed: shown.removed })}
        </Text>
      ) : null}
      <Text style={[styles.note, { color: palette.subtle }]}>{t("editsLoadedOnly")}</Text>
      {earlier}
      {shown.moreFiles ? <Text style={[styles.note, { color: palette.wait }]}>{t("editsMoreFiles", { count: EDIT_FILES_MAX })}</Text> : null}
    </View>
  );

  const empty = (
    <View style={[styles.emptyCard, { backgroundColor: palette.surface, borderColor: palette.border }]}>
      <Text style={[styles.emptyTitle, { color: palette.text }]}>
        {scope === "last" ? t("editsEmptyLastTitle") : t("editsEmptyAllTitle")}
      </Text>
      <Text style={[styles.emptyBody, { color: palette.textMuted }]}>{scope === "last" ? t("editsEmptyLastBody") : t("editsEmptyAllBody")}</Text>
    </View>
  );

  return (
    <Screen title={t("editsScreenTitle")} onBack={() => router.back()} maxWidth={SESSION_MAX_WIDTH}>
      {!messages ? (
        <View style={styles.center}>
          <View style={[styles.emptyCard, { backgroundColor: palette.surface, borderColor: palette.border }]}>
            <Text style={[styles.emptyTitle, { color: palette.text }]}>{t("editsNotLoadedTitle")}</Text>
            <Text style={[styles.emptyBody, { color: palette.textMuted }]}>{t("editsNotLoadedBody")}</Text>
          </View>
        </View>
      ) : (
        <FlatList
          data={shown.files}
          keyExtractor={(item) => item.id}
          renderItem={renderFile}
          ListHeaderComponent={header}
          ListEmptyComponent={empty}
          ListFooterComponent={<Text style={[styles.note, styles.footNote, { color: palette.subtle }]}>{t("editsToolNote")}</Text>}
          contentContainerStyle={[styles.list, layout.narrow ? styles.listNarrow : null]}
        />
      )}
    </Screen>
  );
}

const styles = StyleSheet.create({
  pressed: { opacity: 0.65 },
  center: { flex: 1, justifyContent: "center", padding: 20 },
  list: { paddingHorizontal: 20, paddingBottom: 28, gap: 10 },
  listNarrow: { paddingHorizontal: 14 },
  headWrap: { gap: 10, marginBottom: 4 },
  scopeRow: { flexDirection: "row", gap: 8 },
  scopeBtn: { flex: 1, minHeight: 44, borderRadius: radius.pill, borderWidth: 1, paddingHorizontal: 12, alignItems: "center", justifyContent: "center" },
  scopeText: { fontSize: 14 },
  summary: { fontFamily: MONO, fontSize: 13, fontWeight: "600", fontVariant: ["tabular-nums"] },
  note: { fontSize: 12.5, lineHeight: 18 },
  footNote: { textAlign: "center", paddingTop: 8 },
  earlierBtn: { minHeight: 44, borderRadius: radius.pill, borderWidth: StyleSheet.hairlineWidth, paddingHorizontal: 16, paddingVertical: 10, alignItems: "center", justifyContent: "center" },
  earlierText: { fontSize: 14, fontWeight: "600", textAlign: "center" },
  emptyCard: { borderRadius: radius.lg, borderWidth: StyleSheet.hairlineWidth, padding: 18, gap: 8 },
  emptyTitle: { fontSize: 16, fontWeight: "700" },
  emptyBody: { fontSize: 14, lineHeight: 20 },
  fileRow: { minHeight: 56, borderRadius: radius.md, borderWidth: StyleSheet.hairlineWidth, paddingHorizontal: 14, paddingVertical: 12, flexDirection: "row", alignItems: "center", gap: 10 },
  fileMain: { flex: 1, minWidth: 0, gap: 4 },
  fileName: { fontFamily: MONO, fontSize: 13.5, fontWeight: "700" },
  fileDir: { fontFamily: MONO, fontSize: 11.5 },
  metaRow: { flexDirection: "row", alignItems: "center", gap: 8, marginTop: 2 },
  metaWrap: { flexWrap: "wrap" },
  counts: { fontFamily: MONO, fontSize: 12, fontWeight: "700", fontVariant: ["tabular-nums"] },
  metaText: { fontSize: 12 },
  tag: { borderRadius: 6, borderWidth: StyleSheet.hairlineWidth, paddingHorizontal: 6, paddingVertical: 2 },
  tagText: { fontSize: 11, fontWeight: "600" },
});
