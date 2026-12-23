import { useState, type Dispatch, type SetStateAction } from "react";
import { SettingsFolderRow } from "../../components/settings/SettingsFolderRow";
import { SettingsFootnote } from "../../components/settings/SettingsFootnote";
import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsConfirmBar } from "../../components/settings/SettingsInlineConfirm";
import { SettingsInput } from "../../components/settings/SettingsInput";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { SettingsSelect } from "../../components/settings/SettingsSelect";
import { SettingsToggleRow } from "../../components/settings/SettingsToggleRow";
import type { IslandSettings } from "../../lib/settings/types";
import { AFTER_SELECTS, CARD_SECONDS, DEFAULT_FILE_NAME, DELAY_SECONDS, HISTORY_DAYS, MAX_FILE_NAME_CHARS, SAVE_FORMATS, SHORTCUT_PANEL_CORNERS, SHORTCUT_PANEL_STATES, type CardSeconds, type DelaySeconds, type AfterSelect, type HistoryDays, type SaveFormat, type ScreenshotSettings, type ShortcutPanelCorner, type ShortcutPanelState } from "./settings";
import { RecordSettingsGroup } from "./RecordSettingsGroup";
import { ReadTextSettingsGroup } from "./ReadTextSettingsGroup";
import { useScreenshotSettings } from "./useScreenshotSettings";
import { useHistoryClearing } from "./useHistoryClearing";
import { useTranslation } from "../../i18n";
import { isMacOS } from "../../lib/platform";
import { shortcutLabel } from "../../lib/shortcut/shortcut";
import { AllShortcutsLink } from "../../components/settings/AllShortcutsLink";
import { SlotView } from "../plugin-kernel/SlotView";
import { settingsSections } from "../plugin-kernel/settingsSlots";

type ScreenshotSectionProps = {
  settings: IslandSettings;
  onSettingsChange: (settings: IslandSettings) => void;
  onOpenShortcuts: () => void;
  screenshot: ScreenshotSettings;
  onScreenshotChange: Dispatch<SetStateAction<ScreenshotSettings>>;
  folderDraft: string;
  onFolderDraftChange: (folder: string) => void;
  onSaveFolder: () => void;
};

function ShortcutsSection({ onOpenShortcuts, screenshot, onScreenshotChange: setScreenshot }: ScreenshotSectionProps) {
  const text = useTranslation().settings.screenshot;
  const region = screenshot.shortcuts.region;
  return (
    <SettingsGroup>
      <SettingsRow
        searchable={false}
        title={text.shortcutsTitle}
        description={`${text.actions.region} ${region ? shortcutLabel(region) : text.shortcutOff}`}
        control={<AllShortcutsLink onOpen={onOpenShortcuts} />}
      />
      {!isMacOS && (
        <SettingsToggleRow
          title={text.printScreen}
          hint={text.printScreenHint}
          checked={screenshot.printScreen}
          onChange={(printScreen) => setScreenshot({ ...screenshot, printScreen })}
        />
      )}
    </SettingsGroup>
  );
}

function CapturingSection({ settings, onSettingsChange, screenshot, onScreenshotChange: setScreenshot }: ScreenshotSectionProps) {
  const text = useTranslation().settings.screenshot;
  return (
    <SettingsGroup title={text.whileCapturingTitle}>
      <SettingsToggleRow
        title={text.guides}
        hint={text.guidesHint}
        checked={settings.screenshotGuides}
        onChange={(screenshotGuides) => onSettingsChange({ ...settings, screenshotGuides })}
      />
      <SettingsRow
        title={text.shortcutPanel}
        hint={text.shortcutPanelHint}
        control={
          <SettingsSelect
            value={screenshot.shortcutPanel}
            options={SHORTCUT_PANEL_STATES.map((state) => ({ value: state, label: text.shortcutPanelStates[state] }))}
            ariaLabel={text.shortcutPanel}
            onChange={(state) => setScreenshot({ ...screenshot, shortcutPanel: state as ShortcutPanelState })}
          />
        }
      />
      {screenshot.shortcutPanel !== "off" && (
        <SettingsRow
          title={text.shortcutCorner}
          hint={text.shortcutCornerHint}
          control={
            <SettingsSelect
              value={screenshot.shortcutCorner}
              options={SHORTCUT_PANEL_CORNERS.map((corner) => ({ value: corner, label: text.shortcutCorners[corner] }))}
              ariaLabel={text.shortcutCorner}
              onChange={(corner) => setScreenshot({ ...screenshot, shortcutCorner: corner as ShortcutPanelCorner })}
            />
          }
        />
      )}
      <SettingsRow
        title={text.delaySeconds}
        hint={text.delaySecondsHint}
        control={
          <SettingsSelect
            value={String(screenshot.delaySeconds)}
            options={DELAY_SECONDS.map((seconds) => ({ value: String(seconds), label: text.delaySecondsOption(seconds) }))}
            ariaLabel={text.delaySeconds}
            onChange={(seconds) => setScreenshot({ ...screenshot, delaySeconds: Number(seconds) as DelaySeconds })}
          />
        }
      />
    </SettingsGroup>
  );
}

function FileNameRow({ screenshot, onScreenshotChange }: Pick<ScreenshotSectionProps, "screenshot" | "onScreenshotChange">) {
  const text = useTranslation().settings.screenshot;
  const [draft, setDraft] = useState(screenshot.fileName);
  const save = () => {
    const name = draft.trim().slice(0, MAX_FILE_NAME_CHARS);
    setDraft(name);
    if (name !== screenshot.fileName) onScreenshotChange({ ...screenshot, fileName: name });
  };
  return (
    <SettingsRow
      title={text.fileName}
      hint={text.fileNameHint}
      control={
        <SettingsInput
          monospace
          value={draft}
          maxLength={MAX_FILE_NAME_CHARS}
          placeholder={DEFAULT_FILE_NAME}
          aria-label={text.fileName}
          onChange={(event) => setDraft(event.currentTarget.value)}
          onBlur={save}
          onKeyDown={(event) => {
            if (event.key === "Enter") save();
          }}
        />
      }
    />
  );
}

function AfterSection({ screenshot, onScreenshotChange: setScreenshot, folderDraft, onFolderDraftChange, onSaveFolder }: ScreenshotSectionProps) {
  const settingsText = useTranslation().settings;
  const text = settingsText.screenshot;
  const dataHome = settingsText.dataHome;
  const history = useHistoryClearing(screenshot.historyDays);
  return (
    <SettingsGroup title={text.afterTitle}>
      <SettingsRow
        title={text.afterSelect}
        hint={text.afterSelectHint}
        control={
          <SettingsSelect
            value={screenshot.afterSelect}
            options={AFTER_SELECTS.map((after) => ({ value: after, label: text.afterSelects[after] }))}
            ariaLabel={text.afterSelect}
            onChange={(after) => setScreenshot({ ...screenshot, afterSelect: after as AfterSelect })}
          />
        }
      />
      <SettingsFolderRow
        title={text.saveFolder}
        hint={isMacOS ? text.saveFolderHintMac : text.saveFolderHint}
        value={folderDraft}
        placeholder={text.saveFolderPlaceholder}
        ariaLabel={text.saveFolder}
        revealPath={folderDraft.trim() || null}
        revealLabel={isMacOS ? dataHome.revealMac : dataHome.reveal}
        browseTitle={text.saveFolder}
        browseLabel={dataHome.change}
        resetLabel={folderDraft.trim() ? dataHome.useDefault : undefined}
        onChange={onFolderDraftChange}
        onSubmit={onSaveFolder}
        onPick={(picked) => {
          onFolderDraftChange(picked);
          setScreenshot({ ...screenshot, saveFolder: picked });
        }}
        onReset={folderDraft.trim() ? () => { onFolderDraftChange(""); setScreenshot({ ...screenshot, saveFolder: "" }); } : undefined}
      />
      <FileNameRow screenshot={screenshot} onScreenshotChange={setScreenshot} />
      <SettingsRow
        title={text.saveFormat}
        hint={text.saveFormatHint}
        control={
          <SettingsSelect
            value={screenshot.saveFormat}
            options={SAVE_FORMATS.map((format) => ({ value: format, label: text.saveFormats[format] }))}
            ariaLabel={text.saveFormat}
            onChange={(format) => setScreenshot({ ...screenshot, saveFormat: format as SaveFormat })}
          />
        }
      />
      <SettingsRow
        title={text.cardSeconds}
        hint={text.cardSecondsHint}
        control={
          <SettingsSelect
            value={String(screenshot.cardSeconds)}
            options={CARD_SECONDS.map((seconds) => ({ value: String(seconds), label: text.cardSecondsOption(seconds) }))}
            ariaLabel={text.cardSeconds}
            onChange={(seconds) => setScreenshot({ ...screenshot, cardSeconds: Number(seconds) as CardSeconds })}
          />
        }
      />
      <SettingsRow
        title={text.historyDays}
        hint={text.historyDaysHint}
        control={
          <SettingsSelect
            value={String(screenshot.historyDays)}
            options={HISTORY_DAYS.map((days) => ({ value: String(days), label: text.historyDaysOption(days) }))}
            ariaLabel={text.historyDays}
            onChange={(days) => {
              setScreenshot({ ...screenshot, historyDays: Number(days) as HistoryDays });
              history.chose(Number(days));
            }}
          />
        }
      />
      {history.asking && (
        <div ref={history.bar}>
          <SettingsConfirmBar message={text.historyClearAsk} confirmLabel={text.historyClear} cancelLabel={text.historyKeep} onConfirm={history.clear} onCancel={history.keep} />
        </div>
      )}
      {history.failed && <SettingsFootnote text={text.historyClearFailed} />}
      <SettingsToggleRow
        title={text.historyText}
        hint={text.historyTextHint}
        checked={screenshot.historyText}
        onChange={(historyText) => setScreenshot({ ...screenshot, historyText })}
      />
      <SettingsToggleRow
        title={text.agentSource}
        hint={text.agentSourceHint}
        checked={screenshot.agentSource}
        onChange={(agentSource) => setScreenshot({ ...screenshot, agentSource })}
      />
      <SettingsToggleRow
        title={text.restorePins}
        hint={text.restorePinsHint}
        checked={screenshot.restorePins}
        onChange={(restorePins) => setScreenshot({ ...screenshot, restorePins })}
      />
    </SettingsGroup>
  );
}

function AskSection({ screenshot, onScreenshotChange: setScreenshot }: ScreenshotSectionProps) {
  const text = useTranslation().settings.screenshot;
  return (
    <SettingsGroup title={text.askTitle}>
      <SettingsToggleRow title={text.askAi} hint={text.askAiHint} checked={screenshot.askAi} onChange={(askAi) => setScreenshot({ ...screenshot, askAi })} />
    </SettingsGroup>
  );
}

function RecordSection({ screenshot, onScreenshotChange }: ScreenshotSectionProps) {
  return <RecordSettingsGroup screenshot={screenshot} onChange={onScreenshotChange} />;
}

type ScreenshotTab = "screenshot" | "screenshotRecord";

const sections = settingsSections<ScreenshotSectionProps, ScreenshotTab>();

sections.add({ id: "screenshot.capturing", category: "screenshot", order: 10, component: CapturingSection });
sections.add({ id: "screenshot.after", category: "screenshot", order: 20, component: AfterSection });
sections.add({ id: "screenshot.ask", category: "screenshot", order: 25, component: AskSection });
sections.add({ id: "screenshot.read", category: "screenshot", order: 27, component: ReadTextSettingsGroup });
sections.add({ id: "screenshot.shortcuts", category: "screenshot", order: 30, component: ShortcutsSection });
sections.add({ id: "screenshotRecord.record", category: "screenshotRecord", order: 10, component: RecordSection });

export function ScreenshotSettingsPage({
  tab,
  settings,
  onSettingsChange,
  onOpenShortcuts,
}: {
  tab: ScreenshotTab;
  settings: IslandSettings;
  onSettingsChange: (settings: IslandSettings) => void;
  onOpenShortcuts: () => void;
}) {
  const [screenshot, setScreenshot] = useScreenshotSettings();
  const [folderDraft, setFolderDraft] = useState(screenshot.saveFolder);
  const saveFolder = () => {
    const folder = folderDraft.trim();
    setFolderDraft(folder);
    if (folder !== screenshot.saveFolder) setScreenshot({ ...screenshot, saveFolder: folder });
  };
  const props = { settings, onSettingsChange, onOpenShortcuts, screenshot, onScreenshotChange: setScreenshot, folderDraft, onFolderDraftChange: setFolderDraft, onSaveFolder: saveFolder };
  const shown: ScreenshotTab = tab === "screenshotRecord" ? "screenshotRecord" : "screenshot";

  return <SlotView slot={sections} group={shown} props={props} />;
}
