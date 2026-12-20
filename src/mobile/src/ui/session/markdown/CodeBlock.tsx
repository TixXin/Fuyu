import * as Clipboard from "expo-clipboard";
import { useEffect, useState } from "react";
import { Platform, Pressable, ScrollView, StyleSheet, Text, View } from "react-native";
import { useText } from "../../../i18n/useText.ts";
import { useTheme } from "../../../theme/useTheme.ts";
import { Icon } from "../../Icon.tsx";
import { foldCode } from "./layout.ts";

const MONO = Platform.select({ ios: "Menlo", default: "monospace" });
const FOLD_AFTER = 12;
const COPIED_MS = 1500;

type Props = { lang: string; file: string; text: string };

export function CodeBlock({ lang, file, text }: Props) {
  const palette = useTheme();
  const t = useText();
  const [open, setOpen] = useState(false);
  const [copied, setCopied] = useState(false);
  const fold = foldCode(text, FOLD_AFTER);
  const shown = open ? text : fold.head;
  useEffect(() => {
    if (!copied) return undefined;
    const timer = setTimeout(() => setCopied(false), COPIED_MS);
    return () => clearTimeout(timer);
  }, [copied]);
  const copy = async () => {
    await Clipboard.setStringAsync(text);
    setCopied(true);
  };
  return (
    <View style={[styles.box, { backgroundColor: palette.group, borderColor: palette.border }]}>
      <View style={[styles.bar, { borderBottomColor: palette.border }]}>
        {lang ? <Text style={[styles.lang, { color: palette.text }]}>{lang}</Text> : null}
        <Text numberOfLines={1} style={[styles.file, { color: palette.textMuted }]}>
          {file}
        </Text>
        <Pressable accessibilityRole="button" accessibilityLabel={t("mdCopyCode")} onPress={() => void copy()} style={styles.copy}>
          <Icon name={copied ? "check" : "copy"} size={13} color={palette.textMuted} />
          <Text style={[styles.copyText, { color: palette.textMuted }]}>{copied ? t("mdCopied") : t("mdCopy")}</Text>
        </Pressable>
      </View>
      <ScrollView horizontal nestedScrollEnabled showsHorizontalScrollIndicator style={styles.scroll} contentContainerStyle={styles.scrollInner}>
        <Text selectable style={[styles.code, { color: palette.text }]}>
          {shown}
        </Text>
      </ScrollView>
      {fold.hidden > 0 ? (
        <Pressable accessibilityRole="button" accessibilityState={{ expanded: open }} onPress={() => setOpen(!open)} style={[styles.more, { borderTopColor: palette.border }]}>
          <Icon name={open ? "right" : "down"} size={13} color={palette.textMuted} />
          <Text style={[styles.moreText, { color: palette.textMuted }]}>{open ? t("sessionShowLess") : t("mdMoreLines", { n: fold.hidden })}</Text>
        </Pressable>
      ) : null}
    </View>
  );
}

const styles = StyleSheet.create({
  box: { width: "100%", maxWidth: "100%", borderRadius: 12, borderWidth: StyleSheet.hairlineWidth, overflow: "hidden" },
  bar: { flexDirection: "row", alignItems: "center", gap: 8, paddingLeft: 10, paddingRight: 4, minHeight: 44, borderBottomWidth: StyleSheet.hairlineWidth },
  lang: { fontFamily: MONO, fontSize: 11.5, fontWeight: "700" },
  file: { flex: 1, minWidth: 0, fontFamily: MONO, fontSize: 11.5 },
  copy: { flexDirection: "row", alignItems: "center", gap: 4, minHeight: 44, paddingHorizontal: 8 },
  copyText: { fontSize: 12, fontWeight: "600" },
  scroll: { flexGrow: 0, flexShrink: 0, maxWidth: "100%" },
  scrollInner: { paddingHorizontal: 12, paddingVertical: 10 },
  code: { fontFamily: MONO, fontSize: 12.5, lineHeight: 18 },
  more: { flexDirection: "row", alignItems: "center", gap: 6, paddingHorizontal: 12, minHeight: 44, borderTopWidth: StyleSheet.hairlineWidth },
  moreText: { fontSize: 12.5, fontWeight: "600" },
});
