import { useState } from "react";
import { Pressable, StyleSheet, Text, type TextStyle } from "react-native";
import { useText } from "../../i18n/useText.ts";

type Props = { text: string; lines: number; style: TextStyle | TextStyle[]; linkColor: string };

export function FoldText({ text, lines, style, linkColor }: Props) {
  const t = useText();
  const [open, setOpen] = useState(false);
  const long = text.split("\n").length > lines || text.length > lines * 60;
  return (
    <>
      <Text selectable numberOfLines={long && !open ? lines : undefined} style={style}>
        {text}
      </Text>
      {long ? (
        <Pressable accessibilityRole="button" accessibilityLabel={open ? t("sessionShowLess") : t("sessionShowMore")} onPress={() => setOpen(!open)} style={styles.more}>
          <Text style={[styles.moreText, { color: linkColor }]}>{open ? t("sessionShowLess") : t("sessionShowMore")}</Text>
        </Pressable>
      ) : null}
    </>
  );
}

const styles = StyleSheet.create({
  more: { alignSelf: "flex-start", minHeight: 44, justifyContent: "center", paddingRight: 10 },
  moreText: { fontSize: 13, fontWeight: "700" },
});
