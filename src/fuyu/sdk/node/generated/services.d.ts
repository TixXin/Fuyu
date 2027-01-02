import type { Service, Method, Signal } from '../service.js'
export declare const points: {"IslandPage":"island.page/v2","Header":"island.header/v2","Collapsed":"island.collapsed/v2","Center":"island.center/v2","Line":"island.line/v2","Hover":"island.hover/v2","Banner":"island.banner/v2","Widget":"widget/v2","SideDock":"side-dock.action/v2","Tray":"tray.card/v2","Window":"plugin-window/v1","Settings":"settings.page/v2","Onboarding":"onboarding.step/v1"}
export declare const nodes: {"stack":"stack","text":"text","timeText":"time-text","icon":"icon","badge":"badge","empty":"empty","button":"button","toggle":"toggle","choice":"choice","select":"select","slider":"slider","input":"input","form":"form","list":"list","tabs":"tabs","metric":"metric","progress":"progress","image":"image","menu":"menu","popover":"popover","toast":"toast","textarea":"textarea","viewer":"viewer","code":"code","diff":"diff","markdown":"markdown","table":"table","timeline":"timeline","calendar":"calendar","canvas":"canvas","chat":"chat","sprite":"sprite","chart":"chart","waveform":"waveform","timedText":"timed-text","preview":"preview"}
export declare const features: ["color","colors","backdrop","motion","canvas-parts","waterfall"]
export declare const protocol: 1
export declare const AgentsV1: Service<"agents/v1",
  { sessions: Method<null, Array<import('./contracts.js').AgentsSession>, false>; open: Method<import('./contracts.js').AgentsAgentsKey, import('./contracts.js').AgentsJumpLanded, false> },
  { sessions: Signal<null, Array<import('./contracts.js').AgentsSession>, "state"> },
  {  }>
export declare const ApprovalsV1: Service<"agents.approvals/v1",
  { list: Method<null, Array<import('./contracts.js').AgentsApprovalsApproval>, false>; grant: Method<null, import('./contracts.js').AgentsApprovalsGrant, false>; decide: Method<import('./contracts.js').AgentsApprovalsDecide, null, false> },
  {  },
  { arrived: Signal<null, import('./contracts.js').AgentsApprovalsApproval, "event">; closed: Signal<null, import('./contracts.js').AgentsApprovalsClosed, "event"> }>
export declare const ControlV1: Service<"agents.control/v1",
  { can: Method<import('./contracts.js').AgentsAgentsKey, import('./contracts.js').AgentsControlCan, false>; send: Method<import('./contracts.js').AgentsControlSay, import('./contracts.js').AgentsControlOutcome, false>; interrupt: Method<import('./contracts.js').AgentsAgentsKey, import('./contracts.js').AgentsControlOutcome, false>; new_session_options: Method<import('./contracts.js').AgentsControlNewSessionAsk, import('./contracts.js').AgentsControlNewSessionOptions, false>; start_session: Method<import('./contracts.js').AgentsControlStartSession, import('./contracts.js').AgentsControlStartedSession, false>; archive: Method<import('./contracts.js').AgentsControlMark, null, false>; pin: Method<import('./contracts.js').AgentsControlMark, null, false>; seen: Method<import('./contracts.js').AgentsAgentsKey, null, false> },
  {  },
  {  }>
export declare const HarnessV1: Service<"agents.harness/v1",
  { put: Method<import('./contracts.js').AgentsHarnessPut, null, false>; seen: Method<import('./contracts.js').AgentsHarnessSeen, null, false>; approvals: Method<import('./contracts.js').AgentsHarnessApprovals, null, false>; answered: Method<import('./contracts.js').AgentsHarnessAnswered, null, false>; describe: Method<import('./contracts.js').AgentsHarnessAbout, null, false> },
  { rules: Signal<null, import('./contracts.js').AgentsHarnessRules, "state"> },
  { decide: Signal<null, import('./contracts.js').AgentsApprovalsDecide, "event">; setup: Signal<null, import('./contracts.js').AgentsHarnessSetup, "event">; wanted: Signal<null, null, "event"> }>
export declare const TerminalsV1: Service<"terminals/v1",
  { jump: Method<import('./contracts.js').AgentsJumpGoto, import('./contracts.js').AgentsJumpLanded, false>; in_front: Method<import('./contracts.js').AgentsJumpSessions, Array<string>, false>; window: Method<import('./contracts.js').AgentsJumpGoto, bigint | null, false>; line: Method<import('./contracts.js').AgentsJumpGoto, import('./contracts.js').AgentsJumpLine, false>; type_words: Method<import('./contracts.js').AgentsJumpWords, import('./contracts.js').AgentsJumpWire | null, false>; escape: Method<import('./contracts.js').AgentsJumpGoto, import('./contracts.js').AgentsJumpWire | null, false> },
  {  },
  {  }>
export declare const KeepAwakeV1: Service<"keep-awake/v1",
  { phone: Method<import('./contracts.js').AgentsKeepAwakePhone, null, false>; status: Method<null, import('./contracts.js').AgentsKeepAwakeStatus, false> },
  { status: Signal<null, import('./contracts.js').AgentsKeepAwakeStatus, "state"> },
  {  }>
export declare const TranscriptV1: Service<"agents.transcript/v1",
  { page: Method<import('./contracts.js').AgentsTranscriptAsk, import('./contracts.js').AgentsTranscriptPage, false>; tool_output: Method<import('./contracts.js').AgentsTranscriptToolAsk, import('./contracts.js').AgentsTranscriptToolOutput, false> },
  {  },
  { appended: Signal<import('./contracts.js').AgentsAgentsKey, import('./contracts.js').AgentsTranscriptEntry, "event">; stream: Signal<import('./contracts.js').AgentsAgentsKey, import('./contracts.js').AgentsTranscriptPiece, "event"> }>
export declare const AiV1: Service<"ai/v1",
  { ask: Method<import('./contracts.js').AiAiAsk, import('./contracts.js').AiAiPiece, true>; status: Method<import('./contracts.js').AiAiWhich, import('./contracts.js').AiAiStatus, false> },
  {  },
  { changed: Signal<null, null, "event"> }>
export declare const AskV1: Service<"ask/v1",
  { open: Method<import('./contracts.js').AiAskOpen, null, false> },
  {  },
  {  }>
export declare const TranslatorEnginesV1: Service<"translator.engines/v1",
  { put: Method<import('./contracts.js').AiEnginesEngine, null, false>; remove: Method<import('./contracts.js').AiEnginesId, boolean, false>; take: Method<import('./contracts.js').AiEnginesJob, import('./contracts.js').AiEnginesTaken, false>; answer: Method<import('./contracts.js').AiEnginesAnswer, boolean, false> },
  {  },
  { wanted: Signal<null, import('./contracts.js').AiEnginesWanted, "event">; dropped: Signal<null, import('./contracts.js').AiEnginesJob, "event"> }>
export declare const TranslationV1: Service<"translation/v1",
  { show: Method<import('./contracts.js').AiTranslationShow, null, false> },
  {  },
  {  }>
export declare const TranslatorV1: Service<"translator/v1",
  { translate: Method<import('./contracts.js').AiTranslatorTranslate, import('./contracts.js').AiTranslatorTranslated, false>; rewrite: Method<import('./contracts.js').AiTranslatorRewrite, import('./contracts.js').AiAiPiece, true>; engines: Method<null, import('./contracts.js').AiTranslatorEngines, false>; chosen: Method<null, import('./contracts.js').AiAiChoice, false> },
  {  },
  { changed: Signal<null, null, "event"> }>
export declare const AgentUsageV1: Service<"agent-usage/v1",
  { usage: Method<import('./contracts.js').AiUsageAsk, import('./contracts.js').AiUsageReport, false> },
  { report: Signal<null, import('./contracts.js').AiUsageReport, "state"> },
  {  }>
export declare const ScreenshotActionsV1: Service<"screenshot.actions/v1",
  { set: Method<import('./contracts.js').CaptureActionsActions, null, false>; ran: Method<import('./contracts.js').CaptureActionsRan, boolean, false> },
  {  },
  { run: Signal<null, import('./contracts.js').CaptureActionsRun, "event">; wanted: Signal<null, null, "event"> }>
export declare const PinsV1: Service<"pins/v1",
  { pin: Method<import('./contracts.js').CapturePinsPin, import('./contracts.js').CapturePinsPinned, false> },
  {  },
  {  }>
export declare const ScreenshotsV1: Service<"screenshots/v1",
  { take: Method<import('./contracts.js').CaptureScreenshotsTake, import('./contracts.js').CaptureScreenshotsTaken, false> },
  {  },
  {  }>
export declare const HistoryV1: Service<"clipboard-history/v1",
  { list: Method<import('./contracts.js').ClipboardList, import('./contracts.js').ClipboardListing, false>; get: Method<import('./contracts.js').ClipboardId, import('./contracts.js').ClipboardDetail, false>; get_part: Method<import('./contracts.js').ClipboardReadPart, import('./contracts.js').ClipboardTextPart, false>; copy: Method<import('./contracts.js').ClipboardCopyEntry, null, false>; set_favorite: Method<import('./contracts.js').ClipboardSetFavorite, import('./contracts.js').ClipboardCount, false>; remove: Method<import('./contracts.js').ClipboardIds, import('./contracts.js').ClipboardCount, false>; restore: Method<null, import('./contracts.js').ClipboardCount, false>; set_note: Method<import('./contracts.js').ClipboardSetNote, import('./contracts.js').ClipboardEntry, false>; edit: Method<import('./contracts.js').ClipboardEditText, import('./contracts.js').ClipboardEntry, false>; clear: Method<null, import('./contracts.js').ClipboardCount, false>; pause: Method<import('./contracts.js').ClipboardPause, import('./contracts.js').ClipboardStatus, false>; resume: Method<null, import('./contracts.js').ClipboardStatus, false>; status: Method<null, import('./contracts.js').ClipboardStatus, false> },
  {  },
  { recorded: Signal<null, import('./contracts.js').ClipboardRecorded, "event">; changed: Signal<null, import('./contracts.js').ClipboardChanged, "event"> }>
export declare const FileShelfV1: Service<"file-shelf/v1",
  { list: Method<null, Array<import('./contracts.js').ClipboardShelfEntry>, false>; add: Method<import('./contracts.js').ClipboardShelfAdd, import('./contracts.js').ClipboardShelfAdded, false> },
  {  },
  { changed: Signal<null, null, "event"> }>
export declare const SnippetsV1: Service<"snippets/v1",
  { phrases: Method<import('./contracts.js').ClipboardSnippetsFind, import('./contracts.js').ClipboardSnippetsPhrases, false>; fill: Method<import('./contracts.js').ClipboardSnippetsId, import('./contracts.js').ClipboardSnippetsFilled, false>; save: Method<import('./contracts.js').ClipboardSnippetsNewPhrase, import('./contracts.js').ClipboardSnippetsId, false>; bookmark: Method<import('./contracts.js').ClipboardSnippetsNewBookmark, boolean, false>; bookmarked: Method<import('./contracts.js').ClipboardSnippetsAddresses, import('./contracts.js').ClipboardSnippetsAddresses, false> },
  {  },
  { changed: Signal<null, import('./contracts.js').ClipboardSnippetsChanged, "event"> }>
export declare const IslandV1: Service<"island/v1",
  { open: Method<import('./contracts.js').IslandOpen, null, false>; close: Method<null, null, false>; settings: Method<import('./contracts.js').IslandSettings, null, false>; open_window: Method<import('./contracts.js').IslandWindowsOpenInstance, null, false>; close_window: Method<import('./contracts.js').IslandCloseWindow, null, false>; hold: Method<import('./contracts.js').IslandHold, null, false>; stay: Method<import('./contracts.js').IslandStay, null, false>; update_window: Method<import('./contracts.js').IslandWindowsUpdateWindow, null, false>; windows: Method<null, Array<import('./contracts.js').IslandWindowsWindowInfo>, false>; send_to_page: Method<import('./contracts.js').IslandPagePageMessage, null, false>; list_widgets: Method<null, Array<import('./contracts.js').IslandDesktopWidget>, false>; add_widget: Method<import('./contracts.js').IslandAddWidget, import('./contracts.js').IslandDesktopWidget, false>; remove_widget: Method<import('./contracts.js').IslandRemoveWidget, null, false> },
  {  },
  { window_changed: Signal<null, import('./contracts.js').IslandWindowsWindowInfo, "event">; page_message: Signal<null, import('./contracts.js').IslandPagePageMessage, "event"> }>
export declare const LyricsV1: Service<"lyrics/v1",
  { lookup: Method<import('./contracts.js').MediaLyricsLookup, import('./contracts.js').MediaLyricsLyrics | null, false>; sources: Method<null, Array<import('./contracts.js').MediaLyricsSource>, false> },
  { now: Signal<null, import('./contracts.js').MediaLyricsLyrics | null, "state"> },
  {  }>
export declare const LyricsSourceV1: Service<"lyrics.source/v1",
  { put: Method<import('./contracts.js').MediaLyricsSourcePut, null, false>; remove: Method<import('./contracts.js').MediaLyricsSourceId, boolean, false>; answer: Method<import('./contracts.js').MediaLyricsSourceAnswer, null, false> },
  {  },
  { asked: Signal<null, import('./contracts.js').MediaLyricsSourceAsked, "event"> }>
export declare const MediaV1: Service<"media/v1",
  { now: Method<null, import('./contracts.js').MediaMediaNow, false>; players: Method<null, Array<import('./contracts.js').MediaMediaPlayer>, false>; play_pause: Method<import('./contracts.js').MediaMediaTarget, null, false>; next: Method<import('./contracts.js').MediaMediaTarget, null, false>; previous: Method<import('./contracts.js').MediaMediaTarget, null, false>; seek: Method<import('./contracts.js').MediaMediaSeek, null, false>; align: Method<import('./contracts.js').MediaMediaSeek, null, false>; cover: Method<null, import('./contracts.js').MediaMediaCover | null, false> },
  { now: Signal<null, import('./contracts.js').MediaMediaNow, "state"> },
  {  }>
export declare const MessagesV1: Service<"messages/v1",
  { sources: Method<null, Array<import('./contracts.js').MessagesSource>, false>; recent: Method<import('./contracts.js').MessagesWhich, Array<import('./contracts.js').MessagesMessage>, false>; seen: Method<import('./contracts.js').MessagesWhich, null, false>; clear: Method<import('./contracts.js').MessagesWhich, null, false>; post: Method<import('./contracts.js').MessagesPost, null, false> },
  {  },
  { arrived: Signal<null, import('./contracts.js').MessagesMessage, "event">; changed: Signal<null, null, "event">; opened: Signal<null, import('./contracts.js').MessagesOpened, "event"> }>
export declare const CalendarV1: Service<"calendar/v1",
  { events: Method<import('./contracts.js').PlannerCalendarRead, import('./contracts.js').PlannerCalendarEvents, false>; sources: Method<null, import('./contracts.js').PlannerCalendarSources, false> },
  {  },
  { changed: Signal<null, import('./contracts.js').PlannerCalendarChanged, "event"> }>
export declare const CalendarSourceV1: Service<"calendar.source/v1",
  { window: Method<null, import('./contracts.js').PlannerCalendarSourceWindow, false>; put: Method<import('./contracts.js').PlannerCalendarSourceFeed, null, false>; remove: Method<import('./contracts.js').PlannerCalendarSourceId, boolean, false> },
  {  },
  { wanted: Signal<null, import('./contracts.js').PlannerCalendarSourceWindow, "event"> }>
export declare const WorldClocksV1: Service<"world-clocks/v1",
  { cities: Method<null, import('./contracts.js').PlannerClocksCities, false>; focused: Method<null, import('./contracts.js').PlannerClocksFocused, false> },
  {  },
  { changed: Signal<null, import('./contracts.js').PlannerClocksCities, "event"> }>
export declare const CountdownsV1: Service<"countdowns/v1",
  { list: Method<null, import('./contracts.js').PlannerCountdownsListing, false>; primary: Method<null, import('./contracts.js').PlannerCountdownsPrimary, false> },
  {  },
  { changed: Signal<null, import('./contracts.js').PlannerCountdownsListing, "event"> }>
export declare const HolidaysV1: Service<"holidays/v1",
  { days: Method<import('./contracts.js').PlannerHolidaysBetween, import('./contracts.js').PlannerHolidaysDays, false> },
  {  },
  { changed: Signal<null, import('./contracts.js').PlannerHolidaysChanged, "event"> }>
export declare const NotesV1: Service<"notes/v1",
  { get: Method<import('./contracts.js').PlannerNotesAsk, import('./contracts.js').PlannerNotesDaily, false>; set: Method<import('./contracts.js').PlannerNotesWrite, import('./contracts.js').PlannerNotesDaily, false>; attach: Method<import('./contracts.js').PlannerNotesAttach, import('./contracts.js').PlannerNotesDaily, false>; days: Method<import('./contracts.js').PlannerNotesRange, import('./contracts.js').PlannerNotesDays, false> },
  {  },
  { changed: Signal<null, import('./contracts.js').PlannerNotesChanged, "event"> }>
export declare const PomodoroV1: Service<"pomodoro/v1",
  { status: Method<null, import('./contracts.js').PlannerPomodoroStatus, false>; today: Method<null, import('./contracts.js').PlannerPomodoroToday, false> },
  {  },
  { changed: Signal<null, import('./contracts.js').PlannerPomodoroStatus, "event"> }>
export declare const TimersV1: Service<"timers/v1",
  { list: Method<null, import('./contracts.js').PlannerTimersListing, false>; start: Method<import('./contracts.js').PlannerTimersStart, import('./contracts.js').PlannerTimersTimer, false>; pause: Method<import('./contracts.js').PlannerTimersId, import('./contracts.js').PlannerTimersTimer, false>; resume: Method<import('./contracts.js').PlannerTimersId, import('./contracts.js').PlannerTimersTimer, false>; extend: Method<import('./contracts.js').PlannerTimersExtend, import('./contracts.js').PlannerTimersTimer, false>; remove: Method<import('./contracts.js').PlannerTimersId, boolean, false>; dismiss_ringing: Method<null, number, false>; adopt: Method<import('./contracts.js').PlannerTimersAdopt, import('./contracts.js').PlannerTimersAdopted, false> },
  {  },
  { changed: Signal<null, import('./contracts.js').PlannerTimersListing, "event">; due: Signal<null, import('./contracts.js').PlannerTimersDue, "event"> }>
export declare const TodosV1: Service<"todos/v1",
  { list: Method<import('./contracts.js').PlannerTodosList, import('./contracts.js').PlannerTodosListing, false>; get: Method<import('./contracts.js').PlannerTodosId, import('./contracts.js').PlannerTodosTodo, false>; days: Method<import('./contracts.js').PlannerTodosRange, Array<import('./contracts.js').PlannerTodosDay>, false>; add: Method<import('./contracts.js').PlannerTodosAdd, import('./contracts.js').PlannerTodosTodo, false>; update: Method<import('./contracts.js').PlannerTodosUpdate, import('./contracts.js').PlannerTodosTodo, false>; remove: Method<import('./contracts.js').PlannerTodosId, null, false> },
  {  },
  { changed: Signal<null, import('./contracts.js').PlannerTodosChanged, "event"> }>
export declare const BackupsV1: Service<"backup/v1",
  { list: Method<null, Array<import('./contracts.js').PluginsBackupBackup>, false>; make: Method<null, import('./contracts.js').PluginsBackupBackup, false>; restore: Method<import('./contracts.js').PluginsBackupRestore, boolean, false> },
  {  },
  { changed: Signal<null, null, "event"> }>
export declare const CommandsV1: Service<"commands/v1",
  { list: Method<null, Array<import('./contracts.js').PluginsCommandsCommand>, false>; fallback: Method<null, Array<import('./contracts.js').PluginsCommandsCommand>, false>; plugins: Method<null, Array<import('./contracts.js').PluginsCommandsPlugin>, false>; run: Method<import('./contracts.js').PluginsCommandsRun, null, false> },
  {  },
  { changed: Signal<null, null, "event"> }>
export declare const IntentsV1: Service<"intents/v1",
  { find: Method<import('./contracts.js').PluginsIntentsFind, Array<import('./contracts.js').PluginsIntentsTarget>, false>; dispatch: Method<import('./contracts.js').PluginsIntentsDispatch, import('./contracts.js').PluginsIntentsReceipt, false>; answering: Method<import('./contracts.js').PluginsIntentsPayload, Array<import('./contracts.js').PluginsIntentsTarget>, false>; call: Method<import('./contracts.js').PluginsIntentsDispatch, import('./contracts.js').PluginsIntentsAnswered, false> },
  {  },
  {  }>
export declare const NotificationsV1: Service<"notifications/v1",
  { show: Method<import('./contracts.js').PluginsNotificationsShow, import('./contracts.js').PluginsNotificationsDelivery, false>; close: Method<string, null, false> },
  {  },
  { acted: Signal<null, import('./contracts.js').PluginsNotificationsActed, "event"> }>
export declare const OwnSettingsV1: Service<"own-settings/v1",
  { patch: Method<import('./contracts.js').PluginsOwnSettingsPatch, null, false> },
  {  },
  {  }>
export declare const ServicesV1: Service<"services/v1",
  { resolve: Method<Array<string>, Array<import('./contracts.js').PluginsServicesServiceStatus>, false> },
  {  },
  { changed: Signal<null, import('./contracts.js').PluginsServicesChanged, "event"> }>
export declare const SearchV1: Service<"search/v1",
  { open: Method<import('./contracts.js').SearchSearchOpen, null, false>; sources: Method<null, Array<import('./contracts.js').SearchSearchListed>, false>; query: Method<import('./contracts.js').SearchSearchQuery, Array<import('./contracts.js').SearchSearchHit>, false>; run: Method<import('./contracts.js').SearchSearchPick, import('./contracts.js').SearchSearchDone, false> },
  {  },
  { changed: Signal<null, null, "event"> }>
export declare const SearchSourceV1: Service<"search.source/v1",
  { register: Method<import('./contracts.js').SearchSourceSource, import('./contracts.js').SearchSourceHeld, false>; put: Method<import('./contracts.js').SearchSourceItems, import('./contracts.js').SearchSourceHeld, false>; change: Method<import('./contracts.js').SearchSourceChange, import('./contracts.js').SearchSourceHeld, false>; remove: Method<import('./contracts.js').SearchSourceId, boolean, false>; answer: Method<import('./contracts.js').SearchSourceAnswer, boolean, false>; ran: Method<import('./contracts.js').SearchSourceRan, boolean, false> },
  {  },
  { asked: Signal<null, import('./contracts.js').SearchSourceAsked, "event">; run: Signal<null, import('./contracts.js').SearchSourceRun, "event">; wanted: Signal<null, null, "event"> }>
export declare const SyncDataV1: Service<"sync.data/v1",
  { offer: Method<import('./contracts.js').SyncDataOffer, boolean, false>; changed: Method<import('./contracts.js').SyncDataOffer, boolean, false>; give: Method<import('./contracts.js').SyncDataPage, boolean, false>; wrote: Method<import('./contracts.js').SyncDataWritten, boolean, false> },
  {  },
  { asked: Signal<null, import('./contracts.js').SyncDataAsked, "event">; wanted: Signal<null, null, "event">; switched: Signal<null, import('./contracts.js').SyncDataOffer, "event"> }>
export declare const BlobV1: Service<"blob/v1",
  { read: Method<import('./system.js').BaseBlobRead, Uint8Array, false>; size: Method<import('./system.js').BaseBlobId, bigint, false>; save: Method<import('./system.js').BaseBlobSave, import('./system.js').BaseBlobSaved, false>; release: Method<import('./system.js').BaseBlobId, boolean, false>; lend: Method<import('./system.js').BaseBlobLend, null, false> },
  {  },
  {  }>
export declare const TimerV1: Service<"timer/v1",
  { at: Method<import('./system.js').BaseTimerAt, null, false>; after: Method<import('./system.js').BaseTimerAfter, null, false>; ensure: Method<import('./system.js').BaseTimerAfter, boolean, false>; every: Method<import('./system.js').BaseTimerEvery, null, false>; cancel: Method<import('./system.js').BaseTimerCancel, boolean, false>; wait: Method<import('./system.js').BaseTimerWait, null, false>; now: Method<null, import('./system.js').BaseTimerNow, false> },
  {  },
  { due: Signal<null, import('./system.js').BaseTimerDue, "event">; acted: Signal<null, import('./system.js').BaseTimerActed, "event">; clock: Signal<null, import('./system.js').BaseTimerNow, "event"> }>
export declare const ScreenPickV1: Service<"screen-pick/v1",
  { open: Method<import('./system.js').CapturePickOpen, import('./system.js').CapturePickOpened, false>; long: Method<import('./system.js').CapturePickLongShot, import('./system.js').CapturePickOpened, false>; redact: Method<import('./system.js').CapturePickRedact, null, false>; patch: Method<import('./system.js').CapturePickPatching, null, false>; finish: Method<import('./system.js').CapturePickFinish, null, false> },
  {  },
  { picked: Signal<null, import('./system.js').CapturePickPicked, "event"> }>
export declare const PinWindowV1: Service<"pin-window/v1",
  { show: Method<import('./system.js').CapturePinWindowShow, import('./system.js').CapturePinWindowShown, false>; update: Method<import('./system.js').CapturePinWindowUpdate, import('./system.js').CapturePinWindowShown, false>; close: Method<import('./system.js').CapturePinWindowId, boolean, false>; say: Method<import('./system.js').CapturePinWindowSay, null, false>; hide: Method<import('./system.js').CapturePinWindowHide, null, false>; annotate: Method<import('./system.js').CapturePinWindowAnnotate, null, false>; list: Method<null, import('./system.js').CapturePinWindowListed, false> },
  {  },
  { events: Signal<null, import('./system.js').CapturePinWindowPinEvent, "event"> }>
export declare const ScreenRecordV1: Service<"screen-record/v1",
  { start: Method<import('./system.js').CaptureRecordStart, import('./system.js').CaptureRecordStarted, false>; pause: Method<import('./system.js').CaptureRecordPause, import('./system.js').CaptureRecordProgress, false>; stop: Method<import('./system.js').CaptureRecordStop, import('./system.js').CaptureRecordRecorded, false>; cancel: Method<import('./system.js').CaptureRecordCancel, boolean, false>; status: Method<null, import('./system.js').CaptureRecordProgress | null, false> },
  { progress: Signal<null, import('./system.js').CaptureRecordProgress | null, "state"> },
  { ended: Signal<null, import('./system.js').CaptureRecordEnded, "event"> }>
export declare const ScreenV1: Service<"screen/v1",
  { displays: Method<null, import('./system.js').CaptureScreenDisplays, false>; brightness: Method<null, import('./system.js').CaptureScreenBrightness, false>; set_brightness: Method<import('./system.js').CaptureScreenSetBrightness, null, false>; capture: Method<import('./system.js').CaptureScreenCapture, import('./system.js').CaptureScreenCaptured, false>; pixel: Method<import('./system.js').CaptureScreenPoint, import('./system.js').CaptureScreenColor, false>; targets: Method<import('./system.js').CaptureScreenReadTargets, import('./system.js').CaptureScreenTargets, false> },
  { displays: Signal<null, import('./system.js').CaptureScreenDisplays, "state">; brightness: Signal<null, import('./system.js').CaptureScreenBrightnessState, "state"> },
  {  }>
export declare const ArchiveV1: Service<"archive/v1",
  { create: Method<import('./system.js').DataArchiveCreate, import('./system.js').DataArchiveProgress, true> },
  {  },
  {  }>
export declare const DbV1: Service<"db/v1",
  { open: Method<import('./system.js').DataDbOpen, import('./system.js').DataDbOpened, false>; execute: Method<import('./system.js').DataDbExecute, import('./system.js').DataDbChanges, false>; transaction: Method<import('./system.js').DataDbTransaction, Array<import('./system.js').DataDbChanges>, false>; close: Method<import('./system.js').DataDbClose, null, false>; query: Method<import('./system.js').DataDbQuery, import('./system.js').DataDbPage, true> },
  {  },
  { changed: Signal<import('./system.js').DataDbWatch, import('./system.js').DataDbChanged, "event"> }>
export declare const FsV1: Service<"fs/v1",
  { read: Method<import('./system.js').DataFsRead, import('./system.js').DataFsContents, false>; write: Method<import('./system.js').DataFsPut, null, false>; edit: Method<import('./system.js').DataFsEditEdit, null, false>; undo: Method<import('./system.js').DataFsAt, boolean, false>; append: Method<import('./system.js').DataFsPut, null, false>; list: Method<import('./system.js').DataFsAt, import('./system.js').DataFsListing, false>; stat: Method<import('./system.js').DataFsStat, Array<import('./system.js').DataFsStatus>, false>; create_dir: Method<import('./system.js').DataFsAt, null, false>; rename: Method<import('./system.js').DataFsRename, null, false>; transfer: Method<import('./system.js').DataFsTransferTransfer, import('./system.js').DataFsTransferTransferProgress, true>; remove: Method<import('./system.js').DataFsRemove, null, false>; trash: Method<import('./system.js').DataFsAt, null, false>; known_dirs: Method<null, import('./system.js').DataFsKnownDirs, false> },
  {  },
  { changed: Signal<import('./system.js').DataFsWatch, import('./system.js').DataFsChanged, "event"> }>
export declare const ScanV1: Service<"scan/v1",
  { tree: Method<import('./system.js').DataScanTree, import('./system.js').DataScanTreePage, true>; lines: Method<import('./system.js').DataScanLines, import('./system.js').DataScanLinesPage, true>; stream_lines: Method<import('./system.js').DataScanStreamLines, import('./system.js').DataScanStreamLinesPage, true> },
  {  },
  { tail: Signal<import('./system.js').DataScanTail, import('./system.js').DataScanGrown, "event"> }>
export declare const TextV1: Service<"text/v1",
  { pinyin: Method<import('./system.js').DataTextTexts, Array<import('./system.js').DataTextSpelling>, false>; simplify: Method<import('./system.js').DataTextTexts, Array<string>, false>; to_traditional: Method<import('./system.js').DataTextTexts, Array<string>, false>; toml: Method<string, import('../service.js').Json | null, false>; html: Method<import('./system.js').DataTextHtmlRequest, import('./system.js').DataTextArticle, false> },
  {  },
  {  }>
export declare const AccessibilityV1: Service<"accessibility/v1",
  { focused: Method<null, import('./system.js').DesktopAccessibilityFocused, false> },
  { focused: Signal<null, import('./system.js').DesktopAccessibilityFocused | null, "state"> },
  {  }>
export declare const AppsV1: Service<"apps/v1",
  { front: Method<null, import('./system.js').DesktopAppsApp | null, false>; installed: Method<null, Array<import('./system.js').DesktopAppsInstalled>, false>; launch: Method<import('./system.js').DesktopAppsLaunch, null, false>; info: Method<string, import('./system.js').DesktopAppsInfo, false>; activate: Method<import('./system.js').DesktopAppsActivate, null, false> },
  { front: Signal<null, import('./system.js').DesktopAppsApp | null, "state"> },
  { changed: Signal<null, null, "event"> }>
export declare const OsPermissionV1: Service<"os-permission/v1",
  { state: Method<import('./system.js').DesktopPermissionAbout, import('./system.js').DesktopPermissionState, false>; open_settings: Method<import('./system.js').DesktopPermissionPage, null, false> },
  {  },
  { changed: Signal<null, import('./system.js').DesktopPermissionChanged, "event"> }>
export declare const WindowsV1: Service<"windows/v1",
  { list: Method<null, Array<import('./system.js').DesktopWindowsWindow>, false>; front: Method<null, import('./system.js').DesktopWindowsWindow | null, false>; focus: Method<import('./system.js').DesktopWindowsFocus, null, false>; place: Method<import('./system.js').DesktopWindowsPlace, import('./system.js').DesktopWindowsBounds, false>; set_state: Method<import('./system.js').DesktopWindowsSetState, null, false>; covered: Method<null, Array<import('./system.js').DesktopWindowsBounds>, false> },
  { front: Signal<null, import('./system.js').DesktopWindowsWindow | null, "state">; covered: Signal<null, Array<import('./system.js').DesktopWindowsBounds>, "state"> },
  { flashed: Signal<null, import('./system.js').DesktopWindowsWindow, "event"> }>
export declare const ImageV1: Service<"image/v1",
  { info: Method<import('./system.js').ImageImageProbe, import('./system.js').ImageImageInfo, false>; run: Method<import('./system.js').ImageImageRun, import('./system.js').ImageImageMade, false>; thumbnail: Method<import('./system.js').ImageImageThumbnail, import('./system.js').ImageImageMade, false>; icon_of: Method<import('./system.js').ImageImageIconOf, import('./system.js').ImageImageMade, false> },
  {  },
  {  }>
export declare const OcrV1: Service<"ocr/v1",
  { recognize: Method<import('./system.js').ImageOcrLook, import('./system.js').ImageOcrRecognized, false>; read_qr: Method<import('./system.js').ImageOcrLook, import('./system.js').ImageOcrCodes, false>; languages: Method<null, import('./system.js').ImageOcrLanguages, false>; open_language_settings: Method<null, null, false> },
  {  },
  {  }>
export declare const ClipboardV1: Service<"clipboard/v1",
  { read: Method<import('./system.js').InputClipboardRead, import('./system.js').InputClipboardCurrent, false>; write: Method<import('./system.js').InputClipboardWrite, null, false>; formats: Method<null, import('./system.js').InputClipboardFormats, false>; owner: Method<null, import('./system.js').InputClipboardOwner, false>; borrow: Method<import('./system.js').InputClipboardBorrow, import('./system.js').InputClipboardBorrowed, false>; give_back: Method<import('./system.js').InputClipboardGiveBack, null, false> },
  {  },
  { watch: Signal<import('./system.js').InputClipboardWatch, import('./system.js').InputClipboardChange, "event"> }>
export declare const DragV1: Service<"drag/v1",
  { start: Method<import('./system.js').InputDragDragFiles, import('./system.js').InputDragDragOutcome, false> },
  {  },
  {  }>
export declare const HotkeyV1: Service<"hotkey/v1",
  { register: Method<import('./system.js').InputHotkeyRegister, null, false>; unregister: Method<import('./system.js').InputHotkeyUnregister, null, false>; conflicts: Method<import('./system.js').InputHotkeyCheck, import('./system.js').InputHotkeyConflicts, false>; record: Method<null, null, false>; stop_recording: Method<null, null, false>; grab: Method<import('./system.js').InputHotkeyGrab, null, false> },
  {  },
  { pressed: Signal<null, import('./system.js').InputHotkeyHit, "event">; released: Signal<null, import('./system.js').InputHotkeyHit, "event">; recorded: Signal<null, import('./system.js').InputHotkeyRecorded, "event"> }>
export declare const KeyboardV1: Service<"keyboard/v1",
  { type_text: Method<import('./system.js').InputKeyboardTypeText, null, false>; key_tap: Method<import('./system.js').InputKeyboardKeyTap, null, false> },
  {  },
  {  }>
export declare const PasteV1: Service<"paste/v1",
  { paste: Method<import('./system.js').InputPastePaste, import('./system.js').InputPastePasted, false>; target: Method<null, import('./system.js').DesktopAppsApp | null, false>; paste_to: Method<import('./system.js').InputPastePasteTo, import('./system.js').InputPastePasted, false>; send_key: Method<import('./system.js').InputPasteWindowKey, import('./system.js').InputPastePasted, false> },
  {  },
  {  }>
export declare const PointerMonitorV1: Service<"pointer-monitor/v1",
  { set_regions: Method<import('./system.js').InputPointerSetRegions, null, false> },
  {  },
  { region: Signal<null, import('./system.js').InputPointerRegionCrossed, "event">; moved: Signal<import('./system.js').InputPointerMoveWatch, import('./system.js').InputPointerPointerAt, "event"> }>
export declare const SelectionV1: Service<"selection/v1",
  { get: Method<null, import('./system.js').InputSelectionSelection, false> },
  {  },
  { picked: Signal<null, import('./system.js').InputSelectionPicked, "event"> }>
export declare const AppearanceV1: Service<"appearance/v1",
  { current: Method<null, import('./system.js').IntegrationAppearanceLook, false>; theme: Method<null, import('./system.js').IntegrationAppearanceTheme, false>; accent: Method<null, number | null, false>; locale: Method<null, string, false> },
  { changed: Signal<null, import('./system.js').IntegrationAppearanceLook, "state"> },
  {  }>
export declare const DialogV1: Service<"dialog/v1",
  { open_files: Method<import('./system.js').IntegrationDialogOpenFiles, Array<string> | null, false>; open_folder: Method<null, string | null, false>; save_file: Method<import('./system.js').IntegrationDialogSaveFile, string | null, false> },
  {  },
  {  }>
export declare const NotifyV1: Service<"notify/v1",
  { show: Method<import('./system.js').IntegrationNotifyPostPost, null, false>; update: Method<import('./system.js').IntegrationNotifyPostPost, null, false>; close: Method<string, boolean, false>; quiet_state: Method<null, import('./system.js').IntegrationNotifyPostQuiet, false>; access: Method<null, import('./system.js').IntegrationNotifyAllowed, false>; ask: Method<null, import('./system.js').IntegrationNotifyAllowed, false>; senders: Method<null, Array<import('./system.js').IntegrationNotifySender>, false> },
  { others: Signal<import('./system.js').IntegrationNotifyWanted, import('./system.js').IntegrationNotifyNotices, "state">; badges: Signal<import('./system.js').IntegrationNotifyIcons, import('./system.js').IntegrationNotifyBadges, "state"> },
  { pressed: Signal<null, import('./system.js').IntegrationNotifyPostPressed, "event"> }>
export declare const ShellIntegrationV1: Service<"shell-integration/v1",
  { open: Method<import('./system.js').IntegrationShellOpen, null, false>; reveal: Method<import('./system.js').IntegrationShellReveal, null, false>; hide_system_osd: Method<import('./system.js').IntegrationShellHideOsd, null, false>; url_scheme: Method<string, null, false>; file_types: Method<Array<string>, null, false> },
  {  },
  {  }>
export declare const LegacyV1: Service<"legacy/v1",
  { home: Method<null, import('./system.js').LegacyHome, false>; settings: Method<import('./system.js').LegacyWanted, import('./system.js').LegacySettings, false>; adopt_secrets: Method<null, Array<string>, false>; adopt_settings: Method<Record<string, import('../service.js').Json>, Array<string>, false> },
  {  },
  {  }>
export declare const CryptoV1: Service<"crypto/v1",
  { load: Method<import('./system.js').MachineCryptoLoad, import('./system.js').MachineCryptoPair | null, false>; make: Method<null, import('./system.js').MachineCryptoPair, false>; keep: Method<import('./system.js').MachineCryptoKeep, null, false>; erase: Method<import('./system.js').MachineCryptoErase, null, false>; agree: Method<import('./system.js').MachineCryptoAgree, Array<bigint>, false>; seal: Method<import('./system.js').MachineCryptoSeal, import('./system.js').MachineCryptoSealed, false>; open: Method<import('./system.js').MachineCryptoOpen, Uint8Array, false>; sign: Method<import('./system.js').MachineCryptoSign, Uint8Array, false>; hold: Method<Array<bigint>, null, false>; forget: Method<Array<bigint>, null, false>; derive_passphrase: Method<import('./system.js').MachineCryptoSecretboxPassphrase, bigint, false>; make_secret: Method<null, bigint, false>; xchacha20_seal: Method<import('./system.js').MachineCryptoSecretboxXSeal, import('./system.js').MachineCryptoSecretboxBoxed, false>; xchacha20_open: Method<import('./system.js').MachineCryptoSecretboxXOpen, import('./system.js').MachineCryptoSecretboxOpened, false>; stage: Method<import('./system.js').MachineCryptoSecretboxStage, bigint, false>; fetch: Method<bigint, Uint8Array, false>; wrap_secret: Method<import('./system.js').MachineCryptoSecretboxWrap, import('./system.js').MachineCryptoSecretboxBoxed, false>; unwrap_secret: Method<import('./system.js').MachineCryptoSecretboxUnwrap, bigint, false>; load_secret: Method<import('./system.js').MachineCryptoSecretboxLoadSecret, bigint | null, false>; export_recovery: Method<bigint, string, false>; import_recovery: Method<string, bigint, false>; check_value: Method<import('./system.js').MachineCryptoSecretboxCheck, Uint8Array, false>; hash: Method<import('./system.js').MachineCryptoDigestInput, Uint8Array, false>; hmac: Method<import('./system.js').MachineCryptoDigestHmac, Uint8Array, false>; random: Method<number, Uint8Array, false> },
  {  },
  {  }>
export declare const DeviceV1: Service<"device/v1",
  { in_use: Method<null, import('./system.js').MachineDeviceInUse, false>; caps_lock: Method<null, import('./system.js').MachineDeviceLockState, false>; num_lock: Method<null, import('./system.js').MachineDeviceLockState, false>; set_caps_lock: Method<import('./system.js').MachineDeviceSetLock, null, false>; peripherals: Method<null, Array<import('./system.js').MachineDevicePeripheral>, false> },
  { in_use: Signal<null, import('./system.js').MachineDeviceInUse, "state">; caps_lock: Signal<null, import('./system.js').MachineDeviceLockState, "state">; num_lock: Signal<null, import('./system.js').MachineDeviceLockState, "state">; peripherals: Signal<null, Array<import('./system.js').MachineDevicePeripheral>, "state"> },
  {  }>
export declare const PowerV1: Service<"power/v1",
  { is_locked: Method<null, import('./system.js').MachinePowerLocked, false>; idle: Method<null, import('./system.js').MachinePowerIdle, false>; source: Method<null, import('./system.js').MachinePowerSource, false>; lock_screen: Method<null, null, false>; sleep: Method<null, null, false>; display_off: Method<null, null, false> },
  { awake: Signal<import('./system.js').MachinePowerKeepAwake, import('./system.js').MachinePowerAwake, "state">; idle: Signal<import('./system.js').MachinePowerIdleAfter, import('./system.js').MachinePowerIdleState, "state">; source: Signal<null, import('./system.js').MachinePowerSource, "state"> },
  { sleep: Signal<null, null, "event">; wake: Signal<null, null, "event">; lock: Signal<null, null, "event">; unlock: Signal<null, null, "event"> }>
export declare const ProcessV1: Service<"process/v1",
  { run: Method<import('./system.js').MachineProcessRun, import('./system.js').MachineProcessOutput, false> & { readonly split: "output_parts" }; which: Method<import('./system.js').MachineProcessWhich, string | null, false>; login_env: Method<null, Record<string, string>, false>; list: Method<null, Array<import('./system.js').MachineProcessEntry>, false>; info: Method<import('./system.js').MachineProcessPid, import('./system.js').MachineProcessInfo, false>; info_env: Method<import('./system.js').MachineProcessNamed, import('./system.js').MachineProcessInfo, false>; keep: Method<import('./system.js').MachineProcessKeep, import('./system.js').MachineProcessKept, false>; kept: Method<null, Array<import('./system.js').MachineProcessKept>, false>; let_go: Method<import('./system.js').MachineProcessKeptId, boolean, false>; write_stdin: Method<import('./system.js').MachineProcessWriteStdin, null, false>; close_stdin: Method<import('./system.js').MachineProcessKeptId, null, false>; lines: Method<import('./system.js').MachineProcessFollow, Array<import('./system.js').MachineProcessSaid>, false> },
  {  },
  { said: Signal<import('./system.js').MachineProcessFollow, import('./system.js').MachineProcessSaid, "event">; exit: Signal<import('./system.js').MachineProcessWatch, import('./system.js').MachineProcessExit, "event"> }>
export declare const SecretsV1: Service<"secrets/v1",
  { get: Method<import('./system.js').MachineSecretsGet, import('./system.js').MachineSecretsSecret, false>; set: Method<import('./system.js').MachineSecretsSet, null, false>; remove: Method<import('./system.js').MachineSecretsRemove, null, false>; list: Method<import('./system.js').MachineSecretsList, import('./system.js').MachineSecretsNames, false> },
  {  },
  {  }>
export declare const SysinfoV1: Service<"sysinfo/v1",
  { base: Method<import('./system.js').MachineSysinfoBaseRequest, import('./system.js').MachineSysinfoBaseReading, false>; gpu: Method<import('./system.js').MachineSysinfoGpuRequest, import('./system.js').MachineSysinfoGpuSource, false>; top_programs: Method<import('./system.js').MachineSysinfoTopProgramsRequest, Array<import('./system.js').MachineSysinfoProgramUse>, false>; disk: Method<null, import('./system.js').MachineSysinfoDiskInfo | null, false>; battery: Method<null, import('./system.js').MachineSysinfoBatteryInfo | null, false> },
  { displays_awake: Signal<null, import('./system.js').MachineSysinfoDisplaysAwake, "state"> },
  {  }>
export declare const VolumesV1: Service<"volumes/v1",
  { external: Method<null, Array<import('./system.js').MachineVolumesVolume>, false>; eject: Method<import('./system.js').MachineVolumesEject, null, false> },
  {  },
  { changed: Signal<null, null, "event"> }>
export declare const CharsetV1: Service<"charset/v1",
  { decode: Method<Array<import('./system.js').NetCharsetText>, Array<string>, false> },
  {  },
  {  }>
export declare const HttpServerV1: Service<"http-server/v1",
  { listen: Method<import('./system.js').NetHttpServerListen, import('./system.js').NetHttpServerListening, false>; mount: Method<import('./system.js').NetHttpServerMount, import('./system.js').NetHttpServerMounted, false>; unmount: Method<import('./system.js').NetHttpServerUnmount, null, false>; close: Method<import('./system.js').NetHttpServerClose, null, false>; respond: Method<import('./system.js').NetHttpServerRespond, null, false>; pending: Method<null, Array<import('./system.js').NetHttpServerRequest>, false> & { readonly split: "pending_parts" } },
  {  },
  { request: Signal<null, import('./system.js').NetHttpServerRequest, "event">; gone: Signal<null, import('./system.js').NetHttpServerGone, "event"> }>
export declare const IpcV1: Service<"ipc/v1",
  { open: Method<import('./system.js').NetIpcOpen, import('./system.js').NetIpcOpened, false>; write: Method<import('./system.js').NetIpcWrite, null, false>; write_blob: Method<import('./system.js').NetIpcWriteBlob, null, false>; read: Method<import('./system.js').NetIpcRead, import('./system.js').NetIpcGot, false>; read_blob: Method<import('./system.js').NetIpcReadBlob, import('./system.js').NetIpcKept, false>; close: Method<import('./system.js').NetIpcClose, null, false> },
  {  },
  {  }>
export declare const LanV1: Service<"lan/v1",
  { announce: Method<import('./system.js').NetLanAnnounce, null, false>; quiet: Method<null, null, false> },
  { here: Signal<null, import('./system.js').NetLanHere, "state"> },
  { discovered: Signal<import('./system.js').NetLanBrowse, import('./system.js').NetLanFound, "event"> }>
export declare const LinksV1: Service<"links/v1",
  { listen: Method<import('./system.js').NetLinksListen, import('./system.js').NetLinksListening, false>; unlisten: Method<null, null, false>; dial: Method<import('./system.js').NetLinksDial, null, false>; hang_up: Method<import('./system.js').NetLinksHangUp, null, false>; send: Method<import('./system.js').NetLinksSend, null, false>; hold: Method<import('./system.js').NetLinksHold, null, false>; close: Method<import('./system.js').NetLinksClose, null, false>; list: Method<null, Array<bigint>, false> },
  {  },
  { happened: Signal<null, import('./system.js').NetLinksHappened, "event"> }>
export declare const NetV1: Service<"net/v1",
  { proxy_for: Method<string, string | null, false>; cancel_download: Method<string, boolean, false>; request: Method<import('./system.js').NetNetRequest, import('./system.js').NetNetChunk, true>; download: Method<import('./system.js').NetNetDownloadDownload, import('./system.js').NetNetDownloadProgress, true> },
  { status: Signal<null, import('./system.js').NetNetStatus, "state"> },
  {  }>
export declare const SocketsV1: Service<"sockets/v1",
  { listeners: Method<number, Array<import('./system.js').NetSocketsListener>, false>; listening_of: Method<number, Array<import('./system.js').NetSocketsListening>, false> },
  {  },
  {  }>
export declare const TcpV1: Service<"tcp/v1",
  { open: Method<import('./system.js').NetTcpOpen, import('./system.js').NetTcpOpened, false>; write: Method<import('./system.js').NetTcpWrite, null, false>; read: Method<import('./system.js').NetTcpRead, import('./system.js').NetTcpGot, false>; close: Method<import('./system.js').NetTcpClose, null, false> },
  {  },
  {  }>
export declare const TlsV1: Service<"tls/v1",
  { connect: Method<import('./system.js').NetTlsConnect, import('./system.js').NetTlsConnected, false>; read: Method<import('./system.js').NetTlsRead, import('./system.js').NetTlsGot, false>; write: Method<import('./system.js').NetTlsWrite, null, false>; keep: Method<import('./system.js').NetTlsKeep, import('./system.js').NetTlsKept, false>; close: Method<import('./system.js').NetTlsClose, null, false> },
  {  },
  {  }>
export declare const RelayV1: Service<"relay/v1",
  { listen: Method<import('./system.js').RelayListen, null, false>; pending: Method<null, Array<import('./system.js').RelayAsked>, false>; respond: Method<import('./system.js').RelayRespond, null, false>; hook_line: Method<import('./system.js').RelayHookLine, import('./system.js').RelayHookCommand, false>; program: Method<null, import('./system.js').RelayProgram, false>; vouch: Method<import('./system.js').RelayVouch, boolean, false>; holds: Method<import('./system.js').RelayVouch, boolean, false>; phones: Method<Array<import('./system.js').RelayPhone>, null, false>; number: Method<import('./system.js').RelayShown, bigint, false>; is_phone: Method<null, boolean, false>; by_phone: Method<import('./system.js').RelayShown, string, false>; by_press: Method<import('./system.js').RelayShown, null, false> },
  {  },
  { asked: Signal<null, import('./system.js').RelayAsked, "event">; told: Signal<null, import('./system.js').RelayTold, "event">; gone: Signal<null, import('./system.js').RelayGone, "event">; holders: Signal<null, null, "event"> }>
export declare const AudioV1: Service<"audio/v1",
  { play: Method<import('./system.js').SoundAudioPlay, null, false>; stop: Method<import('./system.js').SoundAudioStop, null, false>; volume: Method<null, import('./system.js').SoundAudioVolume, false>; set_volume: Method<import('./system.js').SoundAudioSetVolume, null, false>; mute: Method<import('./system.js').SoundAudioMute, null, false>; outputs: Method<null, Array<import('./system.js').SoundAudioOutput>, false>; set_output: Method<import('./system.js').SoundAudioSetOutput, null, false> },
  { volume: Signal<null, import('./system.js').SoundAudioVolume, "state">; outputs: Signal<null, Array<import('./system.js').SoundAudioOutput>, "state"> },
  {  }>
export declare const MediaSessionV1: Service<"media-session/v1",
  { sessions: Method<null, import('./system.js').SoundMediaSessionSessions, false>; sounding: Method<null, Array<import('./system.js').SoundMediaSessionSounding>, false>; artwork: Method<import('./system.js').SoundMediaSessionTarget, import('./system.js').SoundMediaSessionArtwork | null, false>; play_pause: Method<import('./system.js').SoundMediaSessionTarget, null, false>; next: Method<import('./system.js').SoundMediaSessionTarget, null, false>; previous: Method<import('./system.js').SoundMediaSessionTarget, null, false>; seek: Method<import('./system.js').SoundMediaSessionSeek, null, false>; shuffle: Method<import('./system.js').SoundMediaSessionSetShuffle, null, false>; repeat: Method<import('./system.js').SoundMediaSessionSetRepeat, null, false>; press: Method<import('./system.js').SoundMediaSessionPress, null, false> },
  { sessions: Signal<null, import('./system.js').SoundMediaSessionSessions, "state"> },
  {  }>
export declare const AudioRecordV1: Service<"audio-record/v1",
  { start: Method<import('./system.js').SoundRecordStart, import('./system.js').SoundRecordStarted, false>; stop: Method<import('./system.js').SoundRecordStop, import('./system.js').SoundRecordRecorded, false>; cancel: Method<import('./system.js').SoundRecordCancel, boolean, false> },
  { level: Signal<null, import('./system.js').SoundRecordLevel | null, "state"> },
  { ended: Signal<null, import('./system.js').SoundRecordEnded, "event"> }>
