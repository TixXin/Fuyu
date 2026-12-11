import type { TextKey } from "../../i18n/zh.ts";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { Jellyfish } from "../jelly/Jellyfish.tsx";
import { JELLY_LOOKS, type JellyLook } from "../jelly/jellyLook.ts";
import { jellyLook, useJellyLook } from "../jelly/useJellyLook.ts";
import { ChoiceCard } from "./ChoiceCard.tsx";

const NAMES: Record<JellyLook, [TextKey, TextKey]> = {
  desktop: ["jellyDesktop", "jellyDesktopHint"],
  vector: ["jellyVector", "jellyVectorHint"],
  flat: ["jellyFlat", "jellyFlatHint"],
  sticker: ["jellySticker", "jellyStickerHint"],
  mono: ["jellyMono", "jellyMonoHint"],
  neon: ["jellyNeon", "jellyNeonHint"],
  chunky: ["jellyChunky", "jellyChunkyHint"],
  fine: ["jellyFine", "jellyFineHint"],
};

export function JellyLookCard() {
  const t = useText();
  const palette = useTheme();
  const value = useJellyLook();
  const light = palette.scheme === "light";
  const choices = JELLY_LOOKS.map((key) => ({
    key,
    title: t(NAMES[key][0]),
    hint: t(NAMES[key][1]),
    lead: <Jellyfish look={key} mood="idle" height={24} light={light} />,
  }));
  return <ChoiceCard<JellyLook> choices={choices} value={value} onChoose={(key) => void jellyLook.set(key)} />;
}
