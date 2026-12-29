mod editor;
mod feedback;
mod focus;
mod receipt;
mod selection;
mod setting;
mod sources;
#[cfg(test)]
mod tests;

use std::{collections::BTreeMap, sync::Arc};

use app_kit::{
    Lang, Opt, Tone,
    form::{Control, Field, FormEvent, Section, Value},
    input::Limits,
};
use app_shell_core::arbiter::notices::{Mode, Notices};
use gpui::{Context, SharedString, Window};

pub(super) use self::setting::{BELL, MODE, PAUSED, SECONDS, SOURCE};
use self::receipt::{Issue, Outcome};
use self::setting::{MODES, STATES, Setting, enabled, mode_option, source_id, state_option};
use super::{FreshSettings, pages};
use crate::{NoticeReceipt, NoticeSave, NoticeSaveError, NoticeSeconds, NoticeSnapshot, NoticeSourceState, NoticeValue,
    Offer, Source, Word};

const RELOAD: &str = "notices/reload";
const RESOLVE: &str = "resolve/";

#[derive(Default)]
pub(super) struct Snapshot {
    values: Notices,
    error: Option<String>,
    sources: Vec<Offer>,
    raw: Option<Arc<NoticeSnapshot>>,
}

impl Snapshot {
    pub(super) fn read(source: &dyn Source) -> Self {
        let Some(raw) = source.notice_snapshot() else { return Self::default() };
        let (values, error) = raw.notices();
        let sources = sources::available(raw.sources().unwrap_or_default().to_vec());
        Self { values, error, sources, raw: Some(Arc::new(raw)) }
    }

    pub(super) fn index_sections(&self, lang: Lang) -> Vec<Section> {
        if self.raw.is_none() {
            return Vec::new();
        }
        make_sections(self, lang, true)
    }

    pub(super) fn source_count(&self) -> usize {
        self.sources.len()
    }

    pub(super) fn catalog_missing(&self) -> bool {
        self.raw.as_ref().is_some_and(|raw| raw.sources().is_none())
    }

    pub(super) fn source_label(&self, plugin: &str, id: &str, lang: Lang) -> Option<SharedString> {
        let wanted = format!("{plugin}#{id}");
        let labels = sources::labels(&self.sources, lang);
        self.sources.iter().zip(labels).find(|(offer, _)| offer.key == wanted).map(|(_, label)| label)
    }

    fn problem(&self) -> Option<Word> {
        if self.raw.is_some() && self.seconds() == NoticeSeconds::Unreadable {
            Some(Word::NoticeUnread)
        } else if self.error.is_some() {
            Some(Word::NoticeInvalid)
        } else {
            self.raw.is_none().then_some(Word::NoticeSnapshotMissing)
        }
    }

    fn seconds(&self) -> NoticeSeconds {
        self.raw.as_ref().map_or(NoticeSeconds::Unreadable, |raw| raw.panel_seconds())
    }

    fn matches(&self, target: &Setting) -> bool {
        if let Setting::Seconds(wanted) = target {
            return matches!(self.seconds(), NoticeSeconds::Stored(n) | NoticeSeconds::Defaulted(n) if n == *wanted);
        }
        target.matches(&self.values)
    }

    fn check(&self, change: &Change) -> Result<(), Word> {
        if let Some(reason) = self.problem() {
            return Err(reason);
        }
        let current = self.raw.as_ref().ok_or(Word::NoticeSnapshotMissing)?;
        if let Setting::Source((plugin, id), _) = &change.target {
            match current.source_state(plugin, id) {
                NoticeSourceState::Missing => return Err(Word::NoticeGone),
                NoticeSourceState::Unknown | NoticeSourceState::NoKernel => return Err(Word::NoticeCatalogMissing),
                NoticeSourceState::Blocked | NoticeSourceState::Disabled | NoticeSourceState::Paused => {
                    return Err(Word::NoticeInactive);
                }
                NoticeSourceState::Ready(_) => {}
            }
        }
        change.from.check_sources(current, &change.target.edit()).map_err(|error| match error {
            NoticeSaveError::InvalidData => Word::NoticeInvalid,
            NoticeSaveError::Conflict => Word::NoticeReplaced,
            _ => Word::NoticeCatalogMissing,
        })?;
        if let Setting::Source(..) = change.target {
            let shown = change.target.current(&self.values);
            current.check_applied(current, &shown.edit()).map_err(|_| Word::NoticeInvalid)?;
        }
        if matches!(change.target, Setting::Seconds(_)) {
            for reading in [change.from.panel_seconds(), current.panel_seconds()] {
                match reading {
                    NoticeSeconds::Invalid => return Err(Word::NoticeSecondsInvalid),
                    NoticeSeconds::Unreadable => return Err(Word::NoticeUnread),
                    _ => {}
                }
            }
            if self.values.mode != Mode::Panel || change.from.mode() != NoticeValue::Stored(Mode::Panel) {
                return Err(Word::NoticeDurationFirst);
            }
        }
        Ok(())
    }
}

pub(super) fn on_page(mut sections: Vec<Section>, page: &str, lang: Lang) -> Vec<Section> {
    let title = Word::NoticeSources.shared(lang);
    sections.retain(|section| {
        let is_reload = section.fields.len() == 1 && section.fields[0].key == RELOAD;
        let of_sources = section.title == title || section.fields.first().is_some_and(|field| field.key.contains(SOURCE));
        is_reload || of_sources == (page == pages::SOURCES)
    });
    for section in sections.iter_mut().filter(|section| section.title == title) {
        section.title = SharedString::default();
    }
    sections
}

fn reload_section(reason: Word, reading: bool, lang: Lang) -> Section {
    let retry = Control::Button {
        label: Word::ReadAgain.shared(lang),
        tone: Tone::Accent,
        confirm: None,
    };
    let mut field = Field::new(RELOAD, reason.shared(lang), retry);
    if reading {
        field.blocked = Word::ReadingSetting.shared(lang);
    }
    Section { fields: vec![field], ..Section::default() }
}

fn select(
    key: impl Into<SharedString>,
    title: SharedString,
    options: Vec<Opt>,
    value: &'static str,
    default: &'static str,
) -> Field {
    Field::new(key, title, Control::Select { options, value: value.into(), search: false })
        .default(Value::Text(default.into()))
}

pub(super) fn sections(snapshot: &Snapshot, lang: Lang) -> Vec<Section> {
    make_sections(snapshot, lang, false)
}

fn make_sections(snapshot: &Snapshot, lang: Lang, for_index: bool) -> Vec<Section> {
    if snapshot.error.is_some() {
        return Vec::new();
    }
    let option = |(id, word): (&'static str, Word)| Opt::new(id, word.shared(lang));
    let values = &snapshot.values;
    let defaults = Notices::default();
    let mut pause = Field::new(PAUSED, Word::NoticePause.shared(lang), Control::Toggle(values.paused))
        .default(Value::Flag(defaults.paused));
    if values.paused {
        pause.help = Word::NoticeResumeHint.shared(lang);
    }
    let bell = Field::new(BELL, Word::NoticeBell.shared(lang), Control::Toggle(values.quiet_button))
        .default(Value::Flag(defaults.quiet_button))
        .help(Word::NoticeBellHint.shared(lang));
    let mut style = Section {
        title: Word::NoticeStyle.shared(lang),
        fields: vec![select(
            MODE,
            Word::NoticeMode.shared(lang),
            MODES.into_iter().map(mode_option).map(option).collect(),
            mode_option(values.mode).0,
            mode_option(defaults.mode).0,
        )],
        ..Section::default()
    };
    if snapshot.seconds() == NoticeSeconds::Invalid {
        if !for_index {
            style.fields.extend(reload_section(Word::NoticeSecondsInvalid, false, lang).fields);
        }
    } else if for_index || values.mode == Mode::Panel {
        let duration = Control::Slider {
            value: f64::from(values.panel_seconds),
            limits: Limits { min: 3.0, max: 10.0, step: 1.0 },
            unit: Word::NoticeSeconds.shared(lang),
            bound: None,
        };
        let mut seconds = Field::new(SECONDS, Word::NoticeDuration.shared(lang), duration)
            .default(Value::Number(f64::from(defaults.panel_seconds)));
        if values.mode != Mode::Panel {
            seconds.blocked = Word::NoticeDurationFirst.shared(lang);
        }
        style.fields.push(seconds);
    }

    let mut by_source = Section { title: Word::NoticeSources.shared(lang), ..Section::default() };
    let labels = sources::labels(&snapshot.sources, lang);
    for (offer, mut label) in snapshot.sources.iter().zip(labels) {
        let Some((plugin, id)) = source_id(&offer.key) else { continue };
        if for_index {
            let name = offer.name(lang);
            if let Some(suffix) = label.strip_prefix(name.as_ref()).and_then(|tail| tail.strip_prefix(" · ")) {
                label = format!("{suffix} · {name}").into();
            }
        }
        let on = enabled(values, &(plugin.to_owned(), id.to_owned()));
        by_source.fields.push(select(
            format!("{SOURCE}{}", offer.key),
            label,
            STATES.into_iter().map(state_option).map(option).collect(),
            state_option(on).0,
            state_option(None).0,
        ));
    }
    if by_source.fields.is_empty() {
        by_source.hint = if snapshot.raw.as_ref().is_some_and(|raw| raw.sources().is_none()) {
            Word::NoticeCatalogMissing.shared(lang)
        } else {
            Word::NoticeEmpty.shared(lang)
        };
    } else if !for_index {
        by_source.hint = Word::NoticeDefaultHint.shared(lang);
    }
    vec![Section { fields: vec![pause, bell], ..Section::default() }, style, by_source]
}

#[derive(Clone)]
struct Change {
    from: Arc<NoticeSnapshot>,
    target: Setting,
    undo: bool,
}

struct Attempt {
    change: Change,
    result: Option<Outcome>,
    confirmed: bool,
}

#[derive(Default)]
pub(super) struct Page {
    attempts: BTreeMap<SharedString, Attempt>,
    checking: BTreeMap<SharedString, u64>,
    undo: Option<(SharedString, Change)>,
    older: Vec<(SharedString, Change)>,
    focus: focus::Attention,
    revision: u64,
    reading: bool,
}

impl Page {
    pub(super) fn reloaded(&mut self, snapshot: &Snapshot) {
        if self.reading && snapshot.problem().is_none() {
            for attempt in self.attempts.values_mut() {
                if let Some(Err(Issue::Reported(receipt @ NoticeReceipt::Unknown(_)))) = attempt.result {
                    attempt.result = Some(Err(Issue::Reviewed(receipt)));
                }
            }
        }
        self.reading = false;
        self.focus.cancel();
        self.reconcile(snapshot);
    }

    fn push_older(&mut self, prior: (SharedString, Change)) {
        if self.older.len() >= super::undo::MOST {
            let excess = self.older.len() + 1 - super::undo::MOST;
            self.older.drain(0..excess);
        }
        self.older.push(prior);
    }

    fn reconcile(&mut self, snapshot: &Snapshot) {
        self.revision += 1;
        if snapshot.problem().is_some() {
            if let Some(prior) = self.undo.take() {
                self.push_older(prior);
            }
            return;
        }
        let stands = |(_, change): &(SharedString, Change)| change.same_original(snapshot);
        self.undo = self.undo.take().filter(stands);
        while self.undo.is_none() && let Some(prior) = self.older.pop() {
            self.undo = Some(prior).filter(stands);
        }
        for (key, attempt) in &mut self.attempts {
            if let Some(Ok(receipt)) = attempt.result && !attempt.change.applied(snapshot) {
                attempt.result = Some(Err(Issue::Reported(receipt)));
                self.focus.failed(key, self.revision);
            }
        }
    }

    fn received(&mut self, key: &SharedString, selection: Result<NoticeSave, NoticeSaveError>, snapshot: &Snapshot) {
        let result = match selection {
            Ok(NoticeSave::Unchanged) => Ok(NoticeReceipt::Unchanged),
            _ => Err(Issue::SelectionChanged),
        };
        self.finish(key, result, snapshot);
    }

    fn finish(&mut self, key: &SharedString, result: Outcome, snapshot: &Snapshot) {
        let Some(attempt) = self.attempts.get_mut(key) else { return };
        if attempt.result.is_some() {
            return;
        }
        self.focus.forget(key);
        if result.is_err() {
            self.focus.failed(key, self.revision);
        }
        let change = &attempt.change;
        attempt.result = Some(result);
        if result == Ok(NoticeReceipt::Written(Ok(()))) && let Some(after) = &snapshot.raw {
            if change.undo {
                self.undo = None;
            } else {
                let next = (key.clone(), Change { from: Arc::clone(after), target: change.original(), undo: true });
                if let Some(prior) = self.undo.replace(next) {
                    self.push_older(prior);
                }
            }
        } else if !attempt.can_retry(snapshot) {
            self.undo = self.undo.take().filter(|(saved, _)| saved != key);
            self.older.retain(|(saved, _)| saved != key);
        }
        if result.is_ok() {
            self.attempts.retain(|other, attempt| key == other || !matches!(attempt.result, Some(Ok(_))));
        }
        self.reconcile(snapshot);
    }

    pub(super) fn has_undo(&self) -> bool {
        self.pending() || self.undo.is_some()
    }

    fn pending(&self) -> bool {
        self.attempts.values().any(|attempt| attempt.result.is_none())
    }
}

impl FreshSettings {
    pub(super) fn notice_event(&mut self, event: &FormEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.loaded || !pages::is_notices(&self.at) || self.notices.reading {
            return;
        }
        match event {
            FormEvent::Press(key) if key == RELOAD && self.rows.contains(key) => {
                self.notices.reading = true;
                self.fill(window, cx);
                self.reload(cx);
            }
            FormEvent::Change { key, value } if self.rows.contains(key) => {
                let current = &self.known.notices;
                if let Some(from) = &current.raw && let Some(target) = Setting::from_field(key, value, current) {
                    self.start_notice(key.clone(), Arc::clone(from), target, window, cx);
                } else {
                    self.fill(window, cx);
                }
            }
            _ => {}
        }
    }

    fn start_notice(
        &mut self, key: SharedString, from: Arc<NoticeSnapshot>, target: Setting,
        window: &mut Window, cx: &mut Context<Self>,
    ) {
        if !self.loaded || !pages::is_notices(&self.at) || self.notices.reading {
            return;
        }
        let change = Change { from, target, undo: false };
        let known = &self.known.notices;
        if !self.rows.contains(&key)
            && (!matches!(change.target, Setting::Source(..)) || known.check(&change).is_ok())
        {
            return;
        }
        if self.notices.attempts.get(&key).is_some_and(|attempt| !matches!(attempt.result, Some(Ok(_)))) {
            self.fill(window, cx);
            return;
        }
        if matches!(change.target, Setting::Mode(_) | Setting::Source(..)) {
            let original = change.original();
            if (original == change.target || !original.matches(&known.values)) && known.check(&change).is_ok() {
                self.notices.focus.cancel();
                self.check_selection(key, change, window, cx);
                return;
            }
        } else if change.target.matches(&change.from.notices().0) {
            self.fill(window, cx);
            return;
        }
        self.save_notice(key, change, false, window, cx);
    }

    fn save_notice(
        &mut self, key: SharedString, change: Change, confirmed: bool,
        window: &mut Window, cx: &mut Context<Self>,
    ) {
        self.notices.checking.remove(&key);
        self.notices.focus.forget(&key);
        let attempt = Attempt { change: change.clone(), result: None, confirmed };
        self.notices.revision += 1;
        self.notices.attempts.insert(key.clone(), attempt);
        if let Err(reason) = self.known.notices.check(&change) {
            self.watch_notice(&key, window, cx);
            self.notices.finish(&key, Err(Issue::Blocked(reason)), &self.known.notices);
            self.show_notice(&key, window, cx);
            return;
        }
        self.changes += 1;
        self.watch_notice(&key, window, cx);
        self.fill(window, cx);
        self.save(
            move |source| change.run(source),
            move |this, (result, latest), window, cx| {
                this.notices.finish(&key, result, &latest);
                this.known.notices = latest;
                if pages::is_notices(&this.at) {
                    this.show_notice(&key, window, cx);
                } else {
                    this.notices.focus.cancel();
                }
                this.panels.look_again(&this.known, cx);
            },
            window,
            cx,
        );
    }
}
