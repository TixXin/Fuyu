import type { IslandSettings } from "../../lib/settings/types";
import { VoiceInputSettingsSection } from "./VoiceInputSettingsSection";
import { useVoiceInputSettings } from "./useVoiceInputSettings";
import { useShortcutOwners } from "../../lib/shortcut/useShortcutOwners";

export function VoiceInputSettingsPage({ settings }: { settings: IslandSettings }) {
  const [voice, setVoice] = useVoiceInputSettings();
  const { takenBy } = useShortcutOwners(settings);
  return <VoiceInputSettingsSection settings={voice} onSettingsChange={setVoice} takenBy={(shortcut) => takenBy(shortcut, "voiceInput")} />;
}
