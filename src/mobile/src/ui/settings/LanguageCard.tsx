import type { LangChoice } from "../../i18n/format.ts";
import { language, useLangChoice } from "../../i18n/language.ts";
import { useText } from "../../i18n/useText.ts";
import { ChoiceCard } from "./ChoiceCard.tsx";

export function LanguageCard({ onPicked }: { onPicked?: () => void } = {}) {
  const t = useText();
  const value = useLangChoice();
  const choices = [
    { key: "system" as const, title: t("langSystem"), hint: t("langSystemHint") },
    { key: "zh" as const, title: "简体中文" },
    { key: "en" as const, title: "English" },
  ];
  return (
    <ChoiceCard<LangChoice>
      choices={choices}
      value={value}
      onChoose={(key) => {
        void language.set(key);
        onPicked?.();
      }}
    />
  );
}
