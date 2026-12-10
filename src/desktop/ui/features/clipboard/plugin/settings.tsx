import { useTranslation } from "../../../i18n";
import { settingsRunners } from "../../plugin-kernel/settingsSlots";
import { useReportShortcutOwners } from "../../../lib/shortcut/useReportShortcutOwners";
import { normalizeClipboardShortcut } from "../shortcut";
import { useClipboardSettings } from "../useClipboardSettings";
import { lazy, type ComponentProps, type ComponentType } from "react";
import { addSettingsCategory } from "../../plugin-kernel/settingsCategories";
import { FeaturePageLink } from "../../../components/settings/FeaturePageLink";
import { shortcutSections, type ShortcutsSectionProps } from "../../plugin-kernel/settingsSlots";
import { ClipboardShortcutGroup } from "../ClipboardShortcutGroup";
import type { IslandSettings } from "../../../lib/settings/types";
import { OWNER } from "./owner.ts";

const ClipboardSettingsPage = lazy(() => import("../ClipboardSettingsPage").then((m) => ({ default: m.ClipboardSettingsPage })));

type PageProps = {
  settings: IslandSettings;
  onOpenShortcuts(): void;
};

function ClipboardShortcutOwners() {
  const t = useTranslation();
  const [clipboard] = useClipboardSettings();
  useReportShortcutOwners("clipboard", 20, clipboard.enabled && clipboard.shortcutEnabled
    ? [{ id: "clipboard", label: t.settings.clipboard.shortcut, shortcut: normalizeClipboardShortcut(clipboard.shortcut), home: "clipboard" }]
    : []);
  return null;
}

settingsRunners.add({ id: "clipboard.shortcut-owners", component: ClipboardShortcutOwners }, OWNER);

function ClipboardShortcutsSection({ onOpenPage, takenBy }: ShortcutsSectionProps) {
  const t = useTranslation();
  const [clipboard, updateClipboard] = useClipboardSettings();
  return (
    <ClipboardShortcutGroup
      title={t.settings.categories.clipboard}
      action={<FeaturePageLink page="clipboard" onOpenPage={onOpenPage} />}
      clipboard={clipboard}
      onClipboardChange={updateClipboard}
      takenBy={takenBy}
      onTurnOn={() => updateClipboard({ ...clipboard, enabled: true })}
    />
  );
}

shortcutSections.add({ id: "shortcuts.clipboard", category: "shortcuts", order: 20, component: ClipboardShortcutsSection }, OWNER);

const clipboardPage = (tab: ComponentProps<typeof ClipboardSettingsPage>["tab"]): ComponentType<PageProps> =>
  function ClipboardPage({ settings, onOpenShortcuts }) {
    return <ClipboardSettingsPage tab={tab} settings={settings} onOpenShortcuts={onOpenShortcuts} />;
  };

addSettingsCategory("clipboard", clipboardPage("clipboard"), OWNER);
addSettingsCategory("clipboardHistory", clipboardPage("clipboardHistory"), OWNER);
addSettingsCategory("clipboardSnippets", clipboardPage("clipboardSnippets"), OWNER);
