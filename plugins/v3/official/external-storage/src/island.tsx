import type { Context } from "@fuyu/plugin-base";
import { Button, EmptyState, Spinner } from "fuyu-plugin/ui";
import { useSyncExternalStore } from "react";
import { EntryRow } from "./EntryRow.tsx";
import { DriveIcon, EjectIcon, PasteIcon, RefreshIcon, SettingsIcon, UpIcon } from "./icons.tsx";
import { bindLocale, currentLocale, onLocaleChange } from "./locale.ts";
import { bindStoragePresence } from "./presence.ts";
import { PAGE_TITLE, textFor } from "./text.ts";
import { formatBytes } from "./types.ts";
import { useStorage } from "./useStorage.ts";
import "./styles.css";

const PAGE_ID = "@fuyu/external-storage";

type SettingsOpener = { settings?: { open?: () => unknown } };

function settingsOpener(ctx: Context): (() => void) | null {
  const holder = (ctx as unknown as SettingsOpener).settings;
  const open = holder?.open;
  return typeof open === "function" ? () => void open.call(holder) : null;
}

export default function apply(ctx: Context) {
  bindLocale(ctx);
  bindStoragePresence(ctx);
  const openSettings = settingsOpener(ctx);

  function ExternalStoragePage() {
    useSyncExternalStore(onLocaleChange, currentLocale);
    const storage = useStorage(ctx);
    const { state, error } = storage;
    const copy = textFor(currentLocale());
    const activeDrive = state.drives.find((d) => d.id === state.activeDriveId) ?? state.drives[0] ?? null;
    const ejecting = Boolean(activeDrive && state.ejectingDriveId === activeDrive.id);

    return (
      <div className="fuyu-ext">
        <div className="fuyu-ext__top">
          <div className="fuyu-ext__head-left">
            <h3 className="fuyu-ext__title">{copy.title}</h3>
            {activeDrive && activeDrive.freeBytes !== null && activeDrive.totalBytes !== null && (
              <span className="fuyu-ext__space">
                {copy.freeSpace(formatBytes(activeDrive.freeBytes), formatBytes(activeDrive.totalBytes))}
              </span>
            )}
          </div>
          <div className="fuyu-ext__head-actions">
            {activeDrive && (
              <button
                type="button"
                className="fuyu-ext__eject"
                disabled={ejecting || state.busy}
                title={copy.eject}
                onClick={() => storage.ejectDrive(activeDrive.id)}
              >
                <EjectIcon size={13} />
                <span>{ejecting ? copy.ejecting : copy.eject}</span>
              </button>
            )}
            <button
              type="button"
              className="fuyu-ext__icon-btn"
              disabled={state.busy}
              title={copy.refresh}
              aria-label={copy.refresh}
              onClick={storage.refresh}
            >
              <RefreshIcon />
            </button>
            {openSettings && (
              <button
                type="button"
                className="fuyu-ext__icon-btn"
                title={copy.settingsTip}
                aria-label={copy.settingsTip}
                onClick={openSettings}
              >
                <SettingsIcon />
              </button>
            )}
          </div>
        </div>

        {state.pendingPrompt && (
          <div className="fuyu-ext__prompt" role="status">
            <span className="fuyu-ext__prompt-text">{copy.promptBanner(state.pendingPrompt.name)}</span>
            <div className="fuyu-ext__prompt-actions">
              <button
                type="button"
                className="fuyu-ext__pill is-primary"
                onClick={() => storage.respondPrompt(state.pendingPrompt!.driveId, "yes")}
              >
                {copy.promptYes}
              </button>
              <button
                type="button"
                className="fuyu-ext__pill"
                onClick={() => storage.respondPrompt(state.pendingPrompt!.driveId, "snooze")}
              >
                {copy.promptSnooze}
              </button>
              <button
                type="button"
                className="fuyu-ext__pill"
                onClick={() => storage.respondPrompt(state.pendingPrompt!.driveId, "no")}
              >
                {copy.promptNo}
              </button>
            </div>
          </div>
        )}

        {state.drives.length === 0 ? (
          <EmptyState
            className="fuyu-ext__empty"
            icon={<DriveIcon size={22} />}
            title={copy.emptyTitle}
            description={copy.emptyBody}
            action={
              <Button size="sm" onClick={storage.refresh}>
                {copy.refresh}
              </Button>
            }
          />
        ) : (
          <>
            {state.drives.length > 1 && (
              <div className="fuyu-ext__drives" role="tablist" aria-label={copy.title}>
                {state.drives.map((drive) => {
                  const active = drive.id === activeDrive?.id;
                  return (
                    <button
                      key={drive.id}
                      type="button"
                      role="tab"
                      aria-selected={active}
                      className={active ? "fuyu-ext__drive-tab is-on" : "fuyu-ext__drive-tab"}
                      title={drive.root}
                      onClick={() => storage.selectDrive(drive.id)}
                    >
                      <DriveIcon size={12} />
                      <span>{drive.name}</span>
                    </button>
                  );
                })}
              </div>
            )}

            <div className="fuyu-ext__nav">
              <button
                type="button"
                className="fuyu-ext__icon-btn"
                disabled={!state.canGoUp || state.busy}
                title={copy.goUp}
                aria-label={copy.goUp}
                onClick={storage.goUp}
              >
                <UpIcon />
              </button>
              <div className="fuyu-ext__crumbs" role="navigation" aria-label={copy.title}>
                {state.breadcrumbs.map((crumb, idx) => (
                  <span key={crumb.path} className="fuyu-ext__crumb-wrap">
                    {idx > 0 && <span className="fuyu-ext__crumb-sep">/</span>}
                    <button
                      type="button"
                      className={idx === state.breadcrumbs.length - 1 ? "fuyu-ext__crumb is-last" : "fuyu-ext__crumb"}
                      onClick={() => storage.navigate(crumb.path)}
                    >
                      {crumb.name}
                    </button>
                  </span>
                ))}
              </div>
              {state.clipboard && (
                <div className="fuyu-ext__clip-actions">
                  <button type="button" className="fuyu-ext__pill is-primary" onClick={storage.paste}>
                    <PasteIcon size={12} />
                    <span>{copy.paste}</span>
                  </button>
                  <button type="button" className="fuyu-ext__pill" onClick={storage.clearClipboard}>
                    {copy.cancelClipboard}
                  </button>
                </div>
              )}
            </div>

            {state.busy && <Spinner size="sm" label={copy.refresh} />}

            {state.entries.length === 0 ? (
              <p className="fuyu-ext__empty-folder">{copy.emptyFolder}</p>
            ) : (
              <ul className="fuyu-ext__list">
                {state.entries.map((entry) => (
                  <EntryRow
                    key={`${state.activeDriveId} ${entry.path}`}
                    entry={entry}
                    copy={copy}
                    canDragOut={state.canDragOut}
                    confirmDelete={state.config.confirmDelete}
                    isCut={state.clipboard?.mode === "cut" && state.clipboard.path === entry.path}
                    onNavigate={storage.navigate}
                    onOpen={storage.openEntry}
                    onReveal={storage.revealEntry}
                    onRename={storage.renameEntry}
                    onCopy={storage.copyEntry}
                    onCut={storage.cutEntry}
                    onDelete={storage.deleteEntry}
                    onDragOut={storage.dragEntry}
                    onSendToShelf={storage.sendToShelf}
                  />
                ))}
              </ul>
            )}
          </>
        )}

        {(state.notice || error) && <p className="fuyu-ext__notice">{state.notice ?? error}</p>}
      </div>
    );
  }

  function ExternalStorageBar() {
    useSyncExternalStore(onLocaleChange, currentLocale);
    const { state } = useStorage(ctx);
    if (!state.config.showOnBar || state.drives.length === 0) return null;
    const copy = textFor(currentLocale());
    const label = state.drives.length === 1 ? copy.barOne(state.drives[0].name) : copy.barLabel(state.drives.length);
    return (
      <span className="fuyu-ext-bar" title={state.drives.map((d) => d.name).join(" · ")}>
        <DriveIcon size={13} />
        <span className="fuyu-ext-bar__label">{label}</span>
      </span>
    );
  }

  ctx.slots.add("island.page/v1", {
    id: PAGE_ID,
    title: PAGE_TITLE,
    component: ExternalStoragePage,
    icon: DriveIcon,
  });

  ctx.slots.add("island.collapsed/v1", {
    id: PAGE_ID,
    opens: PAGE_ID,
    label: PAGE_TITLE,
    component: ExternalStorageBar,
    hideable: true,
  });
}
