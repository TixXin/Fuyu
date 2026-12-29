use app_kit::{
    Lang, Size, Theme, Tone,
    button::Button,
    empty::{Empty, EmptyKind},
    entry::Entry,
    stack::{Fill, Stack},
    text::Text,
    time_text::{Clock, TimeText},
    unit,
};
use gpui::{AnyElement, AppContext, Context, IntoElement, ParentElement, SharedString, Styled, Task, div};

use super::FreshSettings;
use crate::{Word, backups::{Backup, Error, Reason, RestoreReceipt, Snapshot}};

const MEGABYTE: f64 = 1_048_576.0;

pub(super) const PAGE: &str = "backup";

#[derive(Default)]
pub(super) struct Safe {
    shown: Option<Snapshot>,
    rows: Vec<Backup>,
    list_trouble: Option<Error>,
    action_trouble: Option<Error>,
    is_read: bool,
    is_busy: bool,
    is_leaving: bool,
    is_asking: bool,
    read_gen: u64,
    _read: Option<Task<()>>,
    _watch: Option<Task<()>>,
}

const fn why(error: Error) -> Word {
    match error {
        Error::KernelNotReady | Error::ServiceUnavailable => Word::BackupNotReady,
        Error::Busy => Word::BackupBusy,
        Error::Missing | Error::Changed => Word::BackupChanged,
        Error::NoRoom => Word::BackupNoRoom,
        Error::Damaged => Word::BackupDamaged,
        Error::UnknownOutcome => Word::BackupUnknown,
        Error::Failed => Word::BackupFailed,
    }
}

const fn reason(reason: Reason) -> Word {
    match reason {
        Reason::Update => Word::BackupBeforeUpdate,
        Reason::Asked => Word::BackupByHand,
        Reason::BeforeRestore => Word::BackupBeforeRestore,
        _ => Word::BackupOther,
    }
}

fn note(backup: &Backup, lang: Lang) -> SharedString {
    let size = (backup.bytes as f64 / MEGABYTE).max(0.1);
    let files = Word::BackupFiles.text(lang).replace("{}", &backup.files.to_string());
    format!("{} · {size:.1} MB · {files}", backup.version).into()
}

impl FreshSettings {
    pub(super) fn leave_backups(&mut self) {
        self.safe._watch = None;
        self.safe._read = None;
        self.safe.read_gen = self.safe.read_gen.wrapping_add(1);
    }

    pub fn capture_backups(&mut self, rows: Vec<Backup>, cx: &mut Context<Self>) {
        self.safe.rows = rows;
        self.safe.is_read = true;
        self.safe.list_trouble = None;
        self.safe.action_trouble = None;
        cx.notify();
    }

    pub(super) fn read_backups(&mut self, cx: &mut Context<Self>) {
        let Some(backups) = self.source.backups() else {
            self.safe._watch = None;
            self.safe._read = None;
            self.safe.read_gen = self.safe.read_gen.wrapping_add(1);
            self.safe.is_read = true;
            self.safe.list_trouble = Some(Error::ServiceUnavailable);
            return;
        };
        if self.safe._watch.is_none() && let Ok(mut changes) = backups.watch() {
            self.safe._watch = Some(cx.spawn(async move |this, cx| {
                while changes.changed().await.is_ok() {
                    if this.update(cx, |this, cx| {
                        if this.at == PAGE {
                            this.read_backups(cx);
                        }
                    }).is_err() {
                        return;
                    }
                }
            }));
        }
        self.safe.read_gen = self.safe.read_gen.wrapping_add(1);
        let generation = self.safe.read_gen;
        let reading = cx.background_spawn(async move { backups.list().await });
        self.safe._read = Some(cx.spawn(async move |this, cx| {
            let read = reading.await;
            let _ = this.update(cx, |this, cx| {
                if this.safe.read_gen != generation {
                    return;
                }
                this.safe._read = None;
                this.safe.is_read = true;
                match read {
                    Ok(shown) => {
                        this.safe.rows = shown.entries().to_vec();
                        this.safe.rows.sort_by_key(|backup| std::cmp::Reverse(backup.made_at));
                        this.safe.shown = Some(shown);
                        this.safe.list_trouble = None;
                    }
                    Err(error) => this.safe.list_trouble = Some(error),
                }
                cx.notify();
            });
        }));
    }

    fn make_backup(&mut self, cx: &mut Context<Self>) {
        let Some(backups) = self.source.backups().filter(|_| !self.safe.is_busy) else { return };
        self.safe.is_busy = true;
        self.safe.action_trouble = None;
        cx.notify();
        let making = cx.background_spawn(async move { backups.make().await });
        cx.spawn(async move |this, cx| {
            let made = making.await;
            let _ = this.update(cx, |this, cx| {
                this.safe.is_busy = false;
                this.safe.action_trouble = made.err();
                if this.at == PAGE {
                    this.read_backups(cx);
                }
                cx.notify();
            });
        }).detach();
    }

    fn put_back(&mut self, name: String, cx: &mut Context<Self>) {
        let (Some(backups), Some(shown)) = (self.source.backups(), self.safe.shown.clone()) else { return };
        if self.safe.is_busy {
            return;
        }
        self.safe.is_busy = true;
        self.safe.is_asking = true;
        self.safe.action_trouble = None;
        cx.notify();
        let asking = cx.background_spawn(async move { backups.request_restore(&shown, &name).await });
        cx.spawn(async move |this, cx| {
            let asked = asking.await;
            let _ = this.update(cx, |this, cx| {
                this.safe.is_busy = false;
                this.safe.is_asking = false;
                match asked {
                    Ok(receipt) => this.safe.is_leaving = receipt == RestoreReceipt::RestartScheduled,
                    Err(error) => {
                        this.safe.action_trouble = Some(error);
                        if this.at == PAGE {
                            this.read_backups(cx);
                        }
                    }
                }
                cx.notify();
            });
        }).detach();
    }

    pub(super) fn backup_page(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let safe = &self.safe;
        let this = cx.weak_entity();
        let make = Button::new("make", Word::BackupMake.shared(lang)).icon("archive").busy(safe.is_busy && !safe.is_asking).disabled(!safe.is_read || safe.is_asking || safe.is_leaving)
            .on_press(move |_, cx| {
                let _ = this.update(cx, |this, cx| this.make_backup(cx));
            });
        let head = div().w_full().flex().flex_wrap().items_center().gap(theme.space(Size::L))
            .child(div().flex_1().min_w(unit(200.0)).flex().flex_col().gap(theme.space(Size::Xs))
                .child(Text::plain("title", Word::BackupTitle.shared(lang)).bold(true))
                .child(Text::plain("help", Word::BackupHelp.shared(lang)).size(Size::S).paint(Tone::Dim)))
            .child(make);
        let action_trouble = safe.action_trouble.map(|error| Text::plain("trouble", why(error).shared(lang)).size(Size::S).paint(Tone::Warn));
        let list_trouble = safe.list_trouble
            .filter(|error| Some(*error) != safe.action_trouble)
            .map(|error| Text::plain("list-trouble", why(error).shared(lang)).size(Size::S).paint(Tone::Warn));
        let asking = safe.is_asking.then(|| Text::plain("asking", Word::BackupAsking.shared(lang)).size(Size::S).paint(Tone::Info));
        let leaving = safe.is_leaving.then(|| Text::plain("leaving", Word::BackupLeaving.shared(lang)).size(Size::S).paint(Tone::Info));
        let rows = safe.rows.iter().map(|backup| {
            let (this, name) = (cx.weak_entity(), backup.name.clone());
            let title = reason(backup.reason).text(lang);
            let back = Button::new("back", Word::BackupBack.shared(lang)).size(Size::S)
                .name(format!("{} · {title}", Word::BackupBack.text(lang))).disabled(safe.is_busy || safe.is_leaving)
                .on_press(move |_, cx| {
                    let _ = this.update(cx, |this, cx| this.put_back(name.clone(), cx));
                });
            let at = u64::try_from(backup.made_at).unwrap_or_default();
            Entry::new(SharedString::from(backup.name.clone()), reason(backup.reason).shared(lang))
                .icon("archive")
                .note(note(backup, lang))
                .after(TimeText::new("at", Clock::Ago(at)).size(Size::S).paint(Tone::Dim))
                .after(back)
                .into_any_element()
        }).collect::<Vec<_>>();
        let list = if !safe.is_read {
            Empty::new("loading", EmptyKind::Loading, "").rows(3).carded().into_any_element()
        } else if rows.is_empty() {
            Empty::new("none", EmptyKind::Nothing, Word::BackupNone.shared(lang)).icon("archive").into_any_element()
        } else {
            Stack::new("backups").fill(Fill::Card).gap(Size::Xs).children(rows).into_any_element()
        };
        div().w_full().flex().flex_col().gap(theme.space(Size::L))
            .child(Stack::new("make").fill(Fill::Card).padded(Size::L).gap(Size::M).child(head).children(action_trouble).children(list_trouble).children(asking).children(leaving))
            .child(list)
            .child(self.carry_card(theme, cx))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::{Arc, Mutex}, time::Duration};

    use app_kernel::{Hears, Kernel, Launch, Launching, Options, Preferences, Runner, Which};
    use app_kit::{Spec, Theme};
    use fuyu_api::{BoxFuture, Caller, Failure};
    use fuyu_contracts_plugins::backup::{Backups as Api, BackupsV1, FakeBackups, Restore};
    use gpui::{TestAppContext, VisualTestContext};
    use tokio::sync::{mpsc, oneshot};

    use super::*;
    use crate::{Desk, fresh::OpenFresh, tests::lock};

    struct NoPlugins;

    impl Runner for NoPlugins {
        fn launch(&self, _: Launch, _: Arc<dyn Hears>) -> Launching<'_> {
            panic!("backups must not start a plugin")
        }
    }

    #[derive(Default)]
    struct FaultHost {
        data: FakeBackups,
        make_error: Mutex<Option<Failure>>,
        restore_error: Mutex<Option<Failure>>,
    }

    impl Api for FaultHost {
        fn list(&self, caller: Caller, (): ()) -> BoxFuture<'_, Result<Vec<Backup>, Failure>> {
            self.data.list(caller, ())
        }

        fn make(&self, caller: Caller, (): ()) -> BoxFuture<'_, Result<Backup, Failure>> {
            if let Some(error) = lock(&self.make_error).take() {
                return Box::pin(std::future::ready(Err(error)));
            }
            self.data.make(caller, ())
        }

        fn restore(&self, caller: Caller, request: Restore) -> BoxFuture<'_, Result<bool, Failure>> {
            if let Some(error) = lock(&self.restore_error).take() {
                return Box::pin(std::future::ready(Err(error)));
            }
            self.data.restore(caller, request)
        }
    }

    fn settle(view: &gpui::Entity<FreshSettings>, cx: &mut VisualTestContext, done: impl Fn(&FreshSettings) -> bool) {
        const POLLS: u32 = 200;
        let interval = Duration::from_secs(1) / POLLS;
        for _ in 0..POLLS {
            cx.run_until_parked();
            if view.read_with(cx, |view, _| done(view)) {
                return;
            }
            std::thread::sleep(interval);
        }
        panic!("backup state did not settle");
    }

    #[gpui::test]
    fn action_errors_persist_across_refresh_and_leave_drops_watch(cx: &mut TestAppContext) {
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_time().build().unwrap();
        let home = tempfile::tempdir().unwrap();
        let kept = Preferences::open(home.path().join("settings.json")).0;
        let desk = Arc::new(Desk::new(kept.clone()));
        let kernel = {
            let _here = runtime.enter();
            Arc::new(Kernel::new(Options {
                home: home.path().join("engine"),
                runner: Arc::new(NoPlugins),
                tells: Arc::new(|_| {}),
                locale: "zh-CN".into(),
                utc_offset_min: Box::new(|| 0),
                fallback: Default::default(),
                limits: Default::default(),
                runtime: runtime.handle().clone(),
            }))
        };
        let host = Arc::new(FaultHost::default());
        let entry = Backup::new().with_name("one".into()).with_version("1.0.0".into()).with_made_at(1_800_000_000_000);
        host.data.set_backups(vec![entry.clone()]);
        let (opened, mut listening) = mpsc::unbounded_channel();
        let provided = Arc::clone(&host);
        kernel.system("backup", |_| {}, move |ctx| {
            ctx.provide::<BackupsV1>(provided).event(BackupsV1::changed(), move |_, (), out| {
                let (held, closed) = oneshot::channel::<()>();
                let _ = opened.send((out, closed));
                Box::pin(async move {
                    let _held = held;
                    std::future::pending().await
                })
            });
            Ok(())
        }).unwrap();
        runtime.block_on(kernel.start(Which::Nothing));
        desk.ready(Arc::clone(&kernel));
        cx.update(|cx| app_kit::install(Theme::new(&Spec::default()), cx));
        let opened_view = OpenFresh { source: desk, kept, island: None };
        let (view, cx) = cx.add_window_view(move |window, cx| FreshSettings::new(opened_view, window, cx));
        view.update_in(cx, |view, window, cx| view.go(PAGE.into(), window, cx));
        settle(&view, cx, |view| view.safe.is_read && view.safe.shown.is_some());
        assert!(view.read_with(cx, |view, _| view.safe._watch.is_some()));
        let _listener = runtime.block_on(async { tokio::time::timeout(Duration::from_secs(5), listening.recv()).await }).unwrap().unwrap();
        for (code, expected) in [
            (Failure::NOT_READY, Error::ServiceUnavailable),
            ("busy", Error::Busy),
            (Failure::NOT_FOUND, Error::Missing),
            ("no-room", Error::NoRoom),
            ("damaged", Error::Damaged),
            (Failure::TIMEOUT, Error::UnknownOutcome),
            ("other", Error::Failed),
        ] {
            *lock(&host.make_error) = Some(Failure::new(code, "boom"));
            view.update(cx, |view, cx| view.make_backup(cx));
            settle(&view, cx, |view| !view.safe.is_busy && view.safe._read.is_none());
            assert_eq!(view.read_with(cx, |view, _| (view.safe.action_trouble, view.safe.list_trouble)), (Some(expected), None));
        }
        host.data.set_backups(vec![entry.with_files(9)]);
        view.update(cx, |view, cx| view.put_back("one".into(), cx));
        settle(&view, cx, |view| !view.safe.is_busy && view.safe._read.is_none());
        assert_eq!(view.read_with(cx, |view, _| (view.safe.action_trouble, view.safe.list_trouble)), (Some(Error::Changed), None));
        view.update(cx, |view, cx| {
            view.safe.action_trouble = Some(Error::KernelNotReady);
            view.read_backups(cx);
        });
        settle(&view, cx, |view| view.safe._read.is_none());
        assert_eq!(view.read_with(cx, |view, _| view.safe.action_trouble), Some(Error::KernelNotReady));
        let before_gen = view.read_with(cx, |view, _| view.safe.read_gen);
        view.update_in(cx, |view, window, cx| view.go(crate::pages::GENERAL.into(), window, cx));
        assert!(view.read_with(cx, |view, _| view.safe._watch.is_none() && view.safe._read.is_none() && view.safe.read_gen > before_gen));
        runtime.block_on(kernel.close());
    }
}
