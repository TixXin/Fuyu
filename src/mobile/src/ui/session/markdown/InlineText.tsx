import { Platform, Text, type StyleProp, type TextStyle } from "react-native";
import { useLang } from "../../../i18n/useText.ts";
import { useTheme } from "../../../theme/useTheme.ts";
import { openLink } from "../../openLink.ts";
import type { Inline } from "./parse.ts";

const MONO = Platform.select({ ios: "Menlo", default: "monospace" });

function Pieces({ inline, tint }: { inline: Inline[]; tint: { code: string; link: string } }) {
  const lang = useLang();
  return (
    <>
      {inline.map((item, index) => {
        switch (item.kind) {
          case "text":
            return item.text;
          case "code":
            return (
              <Text key={index} style={{ fontFamily: MONO, fontSize: 13, backgroundColor: tint.code }}>
                {` ${item.text} `}
              </Text>
            );
          case "strong":
            return (
              <Text key={index} style={{ fontWeight: "700" }}>
                <Pieces inline={item.children} tint={tint} />
              </Text>
            );
          case "em":
            return (
              <Text key={index} style={{ fontStyle: "italic" }}>
                <Pieces inline={item.children} tint={tint} />
              </Text>
            );
          case "strike":
            return (
              <Text key={index} style={{ textDecorationLine: "line-through" }}>
                <Pieces inline={item.children} tint={tint} />
              </Text>
            );
          case "link":
            return (
              <Text
                key={index}
                accessibilityRole="link"
                onPress={() => openLink(item.href, lang)}
                style={{ color: tint.link, textDecorationLine: "underline" }}
              >
                <Pieces inline={item.children} tint={tint} />
              </Text>
            );
        }
      })}
    </>
  );
}

export function InlineText({ inline, style, numberOfLines }: { inline: Inline[]; style?: StyleProp<TextStyle>; numberOfLines?: number }) {
  const palette = useTheme();
  return (
    <Text selectable numberOfLines={numberOfLines} style={style}>
      <Pieces inline={inline} tint={{ code: palette.fill, link: palette.run }} />
    </Text>
  );
}
