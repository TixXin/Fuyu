import type { Context } from "@fuyu/plugin-base";
import { useCallback, useEffect, useSyncExternalStore } from "react";
import { PauseIcon, PlayIcon, ResetIcon, ScrollTextIcon } from "./icons.tsx";
import { bindLocale, currentLocale, onLocaleChange } from "./locale.ts";
import { METHODS, formatPercent } from "./model.ts";
import { WINDOW_ID } from "./popOut.ts";
import { PrompterView } from "./prompterView.tsx";
import { notePlayback, noteProgress } from "./resume.ts";
import { text } from "./text.ts";
import { usePrompterControls } from "./usePrompterControls.ts";
import "./styles.css";

export default function apply(ctx: Context) {
  bindLocale(ctx);

  function PrompterWindow() {
    useSyncExternalStore(onLocaleChange, currentLocale);
    const { state, error, invokeQuiet, active, togglePlay, syncProgress, reset, stepSpeedBy, stepFontBy } = usePrompterControls(ctx);
    const { settings, playback, instance, pointer } = state;
    useEffect(() => {
      const lost = notePlayback(instance, playback);
      if (lost) invokeQuiet(METHODS.resume, lost);
    }, [instance, playback, invokeQuiet]);
    const handleProgress = useCallback(
      (progress: number, playing?: boolean) => {
        noteProgress(progress, playing);
        syncProgress(progress, playing);
      },
      [syncProgress],
    );
    if (!active) {
      return (
        <div className="fuyu-prompter fuyu-prompter-window">
          <div className="fuyu-prompter__empty">
            <span className="fuyu-prompter__empty-icon" aria-hidden="true">
              <ScrollTextIcon size={20} />
            </span>
            <p className="fuyu-prompter__empty-title">{text.emptyTitle}</p>
          </div>
        </div>
      );
    }
    return (
      <div className="fuyu-prompter fuyu-prompter-window">
        <div className="fuyu-prompter__head">
          <span className="fuyu-prompter__title">{active.title}</span>
          <div className="fuyu-prompter__head-right">
            <span className="fuyu-prompter__meta">{formatPercent(playback.progress)}</span>
            <button type="button" className="fuyu-prompter__icon-btn" onClick={reset} title={text.reset} aria-label={text.reset}>
              <ResetIcon size={13} />
            </button>
            <button
              type="button"
              className="fuyu-prompter__icon-btn"
              onClick={() => togglePlay()}
              title={playback.playing ? text.pause : text.play}
              aria-label={playback.playing ? text.pause : text.play}
            >
              {playback.playing ? <PauseIcon size={12} /> : <PlayIcon size={12} />}
            </button>
          </div>
        </div>
        <PrompterView
          script={active}
          settings={settings}
          playback={playback}
          pointer={pointer}
          onTogglePlay={togglePlay}
          onSyncProgress={handleProgress}
          onReset={reset}
          onStepSpeed={stepSpeedBy}
          onStepFont={stepFontBy}
        />
        {error && <p className="fuyu-prompter__note">{error}</p>}
      </div>
    );
  }

  ctx.slots.add("plugin-window.view/v1", { id: WINDOW_ID, windowId: WINDOW_ID, component: PrompterWindow });
}
