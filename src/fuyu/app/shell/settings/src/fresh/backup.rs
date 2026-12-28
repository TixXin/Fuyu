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
    trouble: Option<Error>,
    is_read: bool,
    is_busy: bool,
    is_leaving: bool,
    is_asking: bool,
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
    pub fn capture_backups(&mut self, rows: Vec<Backup>, cx: &mut Context<Self>) {
        self.safe.rows = rows;
        self.safe.is_read = true;
        self.safe.trouble = None;
        cx.notify();
    }

    pub(super) fn read_backups(&mut self, cx: &mut Context<Self>) {
        let Some(backups) = self.source.backups() else {
            self.safe.is_read = true;
            self.safe.trouble = Some(Error::ServiceUnavailable);
            return;
        };
        if self.safe._watch.is_none() && let Ok(mut changes) = backups.watch() {
            self.safe._watch = Some(cx.spawn(async move |this, cx| {
                while changes.changed().await.is_ok() {
                    if this.update(cx, |this, cx| this.read_backups(cx)).is_err() {
                        return;
                    }
                }
            }));
        }
        let reading = cx.background_spawn(async move { backups.list().await });
        cx.spawn(async move |this, cx| {
            let read = reading.await;
            let _ = this.update(cx, |this, cx| {
                this.safe.is_read = true;
                match read {
                    Ok(shown) => {
                        this.safe.rows = shown.entries().to_vec();
                        this.safe.rows.sort_by_key(|backup| std::cmp::Reverse(backup.made_at));
                        this.safe.shown = Some(shown);
                        this.safe.trouble = None;
                    }
                    Err(error) => this.safe.trouble = Some(error),
                }
                cx.notify();
            });
        }).detach();
    }

    fn make_backup(&mut self, cx: &mut Context<Self>) {
        let Some(backups) = self.source.backups().filter(|_| !self.safe.is_busy) else { return };
        self.safe.is_busy = true;
        self.safe.trouble = None;
        cx.notify();
        let making = cx.background_spawn(async move { backups.make().await });
        cx.spawn(async move |this, cx| {
            let made = making.await;
            let _ = this.update(cx, |this, cx| {
                this.safe.is_busy = false;
                this.safe.trouble = made.err();
                this.read_backups(cx);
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
        self.safe.trouble = None;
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
                        this.safe.trouble = Some(error);
                        this.read_backups(cx);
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
        let trouble = safe.trouble.map(|error| Text::plain("trouble", why(error).shared(lang)).size(Size::S).paint(Tone::Warn));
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
            .child(Stack::new("make").fill(Fill::Card).padded(Size::L).gap(Size::M).child(head).children(trouble).children(asking).children(leaving))
            .child(list)
            .child(self.carry_card(theme, cx))
            .into_any_element()
    }
}
