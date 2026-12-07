import { useState } from "react";
import { SettingsToggleRow } from "../../components/settings/SettingsToggleRow";
import { useTranslation } from "../../i18n";
import { setFirstHintsOff } from "../island/first-hints/hints";
import { loadFirstHints, saveFirstHints } from "../island/first-hints/storage";

export function FeatureTipsRow() {
  const text = useTranslation().settings.project;
  const [on, setOn] = useState(() => !loadFirstHints().off);
  return (
    <SettingsToggleRow
      title={text.tips}
      description={text.tipsHint}
      checked={on}
      onChange={(next) => {
        saveFirstHints(setFirstHintsOff(loadFirstHints(), !next));
        setOn(next);
      }}
    />
  );
}
