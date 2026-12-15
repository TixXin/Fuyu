import "./lib/copyRenamedKeys";
import { devRootOptions, markCrashed, markMounted } from "./devReload";
import { blockBrowserDefaults } from "./lib/browserDefaults";
import { isMacOS } from "./lib/platform";
import React, { type ReactNode } from "react";
import ReactDOM, { type RootOptions } from "react-dom/client";
import "./styles/tokens.css";
import "./styles/fonts.css";
import "./styles/base.css";
import { I18nProvider, loadLocale, preloadI18n, preloadScreenshotI18n } from "./i18n/runtime";
import { QuitGuardToast } from "./components/quit-guard/QuitGuardToast";
import { WindowCrashBoundary } from "./components/window-crash/WindowCrashBoundary";
import { closeWindow, copyDiagnosticSummary, crashOutcome, handleCrash, installCrashReporting, openCrashLog, openDiagnosticIssue, reloadWindow, restartFuyu, retryWindow } from "./lib/crash-report/crashReporter";
import { summarizeError } from "./lib/crash-report/errorSummary";
import { CRASH_RELOAD_WINDOW_MS, crashVariant, recoverStartupFailure, type CrashOutcome } from "./lib/crash-report/recovery";
import { setPluginSettingsOpener } from "./features/plugin-kernel/settingsOpener";
import { prefetchScreenshot } from "./features/screenshot/frame/api";
import {
  flushStartupTraceIfEnabled,
  hasLocalSettingsSnapshot,
  measureAsyncStage,
  notifyIslandFirstFrame,
  recordMilestone,
  shouldDeferSettingsFileSync,
  startupBuffer,
} from "./lib/startupTrace";

blockBrowserDefaults({ mac: isMacOS, dev: import.meta.env.DEV });
installCrashReporting();
if (import.meta.hot) void import("./devCompileError");

async function loadWindowServices(kind: string | null): Promise<void> {
  const { loadWindowServicesFor } = await import("./windowServicesLoader");
  await loadWindowServicesFor(kind);
}

function placedDesktopWidgetIds(): string[] {
  try {
    const raw = window.localStorage.getItem("fuyu-desktop-widgets");
    if (!raw) return [];
    const parsed = JSON.parse(raw) as { widgets?: unknown };
    if (!Array.isArray(parsed?.widgets)) return [];
    const ids: string[] = [];
    for (const item of parsed.widgets) {
      if (typeof item !== "object" || item === null) continue;
      const record = item as { widgetId?: unknown; id?: unknown };
      const widgetId = typeof record.widgetId === "string" ? record.widgetId : typeof record.id === "string" ? record.id : null;
      if (widgetId) ids.push(widgetId);
    }
    return ids;
  } catch {
    return [];
  }
}

async function preloadBuiltinSlots(kind: string | null): Promise<void> {
  if (kind !== null && kind !== "side" && kind !== "desktop-widgets" && kind !== "settings") return;
  const { whenBuiltinSwitchesReady } = await import("./features/plugin-kernel/builtinSwitches");
  await whenBuiltinSwitchesReady();
  if (kind === null) {
    const { ensureIslandBuiltins } = await import("./windows/island/slots/builtins");
    await ensureIslandBuiltins();
  } else if (kind === "side") {
    const { ensureSideDockBuiltins } = await import("./windows/island/slots/sideDockBuiltins");
    await ensureSideDockBuiltins();
  } else if (kind === "desktop-widgets") {
    const { ensureDesktopBuiltins } = await import("./windows/island/slots/desktopBuiltins");
    await ensureDesktopBuiltins(placedDesktopWidgetIds());
  } else if (kind === "settings") {
    const { ensureSettingsBuiltins } = await import("./windows/settings/slots/featureSettings");
    await ensureSettingsBuiltins();
  }
}

async function installFont(): Promise<void> {
  const { installWindowFont } = await import("./lib/theme/windowFont");
  installWindowFont();
}

let settingsClient: Promise<() => Promise<void>> | null = null;

function connectSettings(): Promise<() => Promise<void>> {
  settingsClient ??= import("./lib/settings-backup/startSettingsClient").then((module) => module.connectSettingsClient());
  return settingsClient;
}

async function syncSettingsFile(): Promise<void> {
  const catchUp = await connectSettings();
  await catchUp();
}

const windowKind = new URLSearchParams(window.location.search).get("window");
const traceBuffer = startupBuffer();
recordMilestone(traceBuffer, "script_start");
if (windowKind === "screenshot") prefetchScreenshot();
if (windowKind === null) {
  void measureAsyncStage(traceBuffer, "prefetch_todos", () =>
    import("./features/todos/todoMigration").then((module) => module.prepareTodoStore()),
  );
}
setPluginSettingsOpener((plugin) =>
  import("./windows/settings/api").then((module) => module.openPluginSettingsWindow(plugin)),
);

if (windowKind === null) {
  void import("./windows/island/topEdge").then((module) => module.trackIslandTopEdge());
  void import("./windows/island/notch").then((module) => module.trackIslandNotch());
  void import("./windows/island/autoIslandForm").then((module) => module.trackAutoIslandForm());
  if (import.meta.env.DEV) void import("./windows/island/devFrameProbe");
}

window.addEventListener(
  "pointerdown",
  () => {
    document.documentElement.dataset.inputModality = "pointer";
  },
  true,
);

window.addEventListener(
  "keydown",
  (event) => {
    if (event.key === "Tab") {
      document.documentElement.dataset.inputModality = "keyboard";
    }
  },
  true,
);

async function loadWindow(): Promise<ReactNode> {
  switch (windowKind) {
    case "translation": {
      const { TranslationWindow } = await import("./windows/translation/TranslationWindow");
      return <TranslationWindow />;
    }
    case "settings": {
      const { SettingsWindow } = await import("./windows/settings/SettingsWindow");
      return <SettingsWindow />;
    }
    case "clipboard": {
      const { ClipboardWindow } = await import("./windows/clipboard/ClipboardWindow");
      return <ClipboardWindow />;
    }
    case "clipboard-preview": {
      const { ClipboardPreviewWindow } = await import("./windows/clipboard/ClipboardPreviewWindow");
      return <ClipboardPreviewWindow />;
    }
    case "screenshot": {
      const { ScreenshotOverlay } = await import("./windows/screenshot/ScreenshotOverlay");
      return <ScreenshotOverlay />;
    }
    case "pin": {
      const { PinWindow } = await import("./windows/screenshot/PinWindow");
      return <PinWindow />;
    }
    case "tray-menu": {
      const { TrayMenuWindow } = await import("./windows/tray-menu/TrayMenuWindow");
      return <TrayMenuWindow />;
    }
    case "drag-grid": {
      const { DragGridWindow } = await import("./windows/drag-grid/DragGridWindow");
      return <DragGridWindow />;
    }
    case "onboarding": {
      const { OnboardingWindow } = await import("./windows/onboarding/OnboardingWindow");
      return <OnboardingWindow />;
    }
    case "plugin-window": {
      const { PluginWindowApp } = await import("./windows/plugin-window/PluginWindowApp");
      return <PluginWindowApp />;
    }
    case "plugin-try": {
      const { PluginTryWindow } = await import("./windows/plugin-try/PluginTryWindow");
      return <PluginTryWindow />;
    }
    case "taskbar-lyrics": {
      const { TaskbarLyricsWindow } = await import("./windows/taskbar-lyrics/TaskbarLyricsWindow");
      return <TaskbarLyricsWindow />;
    }
    case "side": {
      const [{ TodosGate }, { SideDockWindow }] = await Promise.all([
        import("./features/todos/TodosGate"),
        import("./windows/side-dock/SideDockWindow"),
      ]);
      return (
        <TodosGate>
          <SideDockWindow />
        </TodosGate>
      );
    }
    case "desktop-widgets": {
      const [{ TodosGate }, { DesktopWidgetsApp }] = await Promise.all([
        import("./features/todos/TodosGate"),
        import("./windows/desktop-widgets/DesktopWidgetsApp"),
      ]);
      return (
        <TodosGate>
          <DesktopWidgetsApp />
        </TodosGate>
      );
    }
    default: {
      const [{ TodosGate }, { IslandApp }] = await Promise.all([
        import("./features/todos/TodosGate"),
        import("./windows/island/IslandApp"),
      ]);
      return (
        <TodosGate>
          <IslandApp />
        </TodosGate>
      );
    }
  }
}

const rootOptions: RootOptions = import.meta.hot
  ? devRootOptions
  : {
      onUncaughtError(error, info) {
        handleCrash("uncaught", error, info.componentStack);
      },
    };

function onWindowCrash(error: unknown, componentStack: string | null) {
  markCrashed();
  return crashOutcome("render", error, componentStack);
}

const crashActions = {
  reload: retryWindow,
  autoReload: reloadWindow,
  restart: restartFuyu,
  openLog: openCrashLog,
  close: closeWindow,
  copySummary: copyDiagnosticSummary,
  reportIssue: (locale: "zh-CN" | "en", message: string) => void openDiagnosticIssue(locale, message),
};

function renderWindow(content: ReactNode, failure?: CrashOutcome & { message: string }) {
  ReactDOM.createRoot(document.getElementById("root") as HTMLElement, rootOptions).render(
    <React.StrictMode>
      <I18nProvider>
        <WindowCrashBoundary
          variant={crashVariant(windowKind)}
          initial={failure}
          dev={Boolean(import.meta.hot)}
          retryAfterMs={CRASH_RELOAD_WINDOW_MS}
          onCrash={onWindowCrash}
          actions={crashActions}
        >
          {content}
          {isMacOS && windowKind !== null && <QuitGuardToast />}
        </WindowCrashBoundary>
      </I18nProvider>
    </React.StrictMode>,
  );
}

const deferSettingsSync = shouldDeferSettingsFileSync(windowKind, hasLocalSettingsSnapshot());

const startup =
  windowKind === "screenshot"
    ? Promise.all([loadWindow(), preloadScreenshotI18n(loadLocale())]).then(([content]) => ({ content, applyFont: null as (() => void) | null }))
    : Promise.all([
        measureAsyncStage(traceBuffer, "load_window_services", () => loadWindowServices(windowKind)),
        measureAsyncStage(traceBuffer, "load_window", loadWindow),
        measureAsyncStage(traceBuffer, "preload_builtin_slots", () => preloadBuiltinSlots(windowKind)),
        deferSettingsSync ? connectSettings() : measureAsyncStage(traceBuffer, "sync_settings_file", syncSettingsFile),
        measureAsyncStage(traceBuffer, "preload_i18n", () => preloadI18n(loadLocale(), windowKind)),
        measureAsyncStage(traceBuffer, "window_font", () => import("./lib/theme/windowFont")),
      ]).then(([, content, , , , fontModule]) => ({ content, applyFont: fontModule.installWindowFont }));

void startup.then(({ content, applyFont }) => {
  applyFont?.();
  recordMilestone(traceBuffer, "react_render");
  renderWindow(content);
  markMounted();
  if (windowKind === null) {
    window.requestAnimationFrame(() => {
      window.requestAnimationFrame(() => {
        recordMilestone(traceBuffer, "first_frame");
        notifyIslandFirstFrame();
        const postPaint = deferSettingsSync
          ? measureAsyncStage(traceBuffer, "sync_settings_file_deferred", syncSettingsFile)
          : Promise.resolve();
        void postPaint.finally(() => {
          recordMilestone(traceBuffer, "data_ready");
          void flushStartupTraceIfEnabled(traceBuffer);
        });
      });
    });
  }
  if (windowKind === "screenshot") {
    window.setTimeout(() => {
      void preloadI18n(loadLocale(), windowKind).catch((error: unknown) => console.error("Failed to preload screenshot i18n", error));
      void installFont().catch((error: unknown) => console.error("Failed to install window font", error));
      void loadWindowServices(windowKind).catch((error: unknown) => console.error("Failed to load screenshot window services", error));
      void syncSettingsFile().catch((error: unknown) => console.error("Failed to sync settings file", error));
    }, 250);
  }
}).catch(async (error: unknown) => {
  console.error("Failed to start the window", error);
  const outcome = crashOutcome("startup", error);
  await recoverStartupFailure({
    outcome: { ...outcome, message: summarizeError(error).message },
    preload: () => preloadI18n(loadLocale(), windowKind),
    render: (failure) => renderWindow(null, failure),
  });
}).catch((error: unknown) => console.error("Failed to show the startup failure", error));
