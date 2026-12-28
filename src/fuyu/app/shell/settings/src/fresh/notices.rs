mod editor;
mod feedback;
mod selection;
mod setting;
mod sources;
#[cfg(test)]
mod tests;

use std::{collections::BTreeMap, sync::Arc};

use app_kit::{
    Lang, Opt, Tone,
    form::{Control, Field, FormEvent, Section, Value},
    input::{EditorFocus, Limits, editor_focus},
};
use app_shell_core::arbiter::notices::{Mode, Notices};
use gpui::{Context, FocusHandle, SharedString, Window};

pub(super) use self::setting::{BELL, MODE, PAUSED, SECONDS, SOURCE};
use self::setting::{MODES, STATES, Setting, enabled, mode_option, source_id, state_option};
use super::FreshSettings;
use crate::{NoticeSave, NoticeSaveError, NoticeSnapshot, NoticeSourceState, Offer, Source, Word, pages::NOTICES};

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

    fn problem(&self) -> Option<Word> {
        if self.error.is_some() {
            Some(Word::NoticeInvalid)
        } else {
            self.raw.is_none().then_some(Word::NoticeSnapshotMissing)
        }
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
        change.from.check_sources(current, &change.target.edit()).map_err(|_| Word::NoticeReplaced)?;
        if matches!(change.target, Setting::Seconds(_)) && self.values.mode != Mode::Panel {
            return Err(Word::NoticeDurationFirst);
        }
        Ok(())
    }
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
    if for_index || values.mode == Mode::Panel {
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

type Outcome = Result<NoticeSave, NoticeSaveError>;

#[derive(Clone)]
struct Change {
    from: Arc<NoticeSnapshot>,
    target: Setting,
    undo: bool,
}

impl Change {
    fn original(&self) -> Setting {
        self.target.current(&self.from.notices().0)
    }

    fn run(&self, source: &dyn Source) -> (Outcome, Snapshot) {
        if matches!(self.target, Setting::Seconds(_)) {
            let latest = Snapshot::read(source);
            if latest.check(self).is_err() {
                return (Err(NoticeSaveError::Conflict), latest);
            }
        }
        let edit = self.target.edit();
        let result = source.edit_notices_from(&self.from, &edit);
        let latest = Snapshot::read(source);
        let result = result.and_then(|saved| {
            let after = latest.raw.as_ref().ok_or(NoticeSaveError::Unavailable)?;
            self.from.check_applied(after, &edit)?;
            if latest.check(self).is_err() || !self.target.matches(&latest.values) {
                return Err(NoticeSaveError::Conflict);
            }
            Ok(saved)
        });
        (result, latest)
    }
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
    focus: Option<(SharedString, FocusHandle)>,
    revision: u64,
    reading: bool,
}

impl Page {
    pub(super) fn reloaded(&mut self, snapshot: &Snapshot) {
        self.reading = false;
        self.reconcile(snapshot);
    }

    fn reconcile(&mut self, snapshot: &Snapshot) {
        self.revision += 1;
        let stands = |(_, change): &(SharedString, Change)| snapshot.check(change).is_ok() && change.original().matches(&snapshot.values);
        self.undo = self.undo.take().filter(stands);
        while self.undo.is_none() && let Some(prior) = self.older.pop() {
            self.undo = Some(prior).filter(stands);
        }
        self.attempts.retain(|_, attempt| {
            !matches!(attempt.result, Some(Ok(_)))
                || snapshot.check(&attempt.change).is_ok() && attempt.change.target.matches(&snapshot.values)
        });
    }

    fn received(&mut self, key: &SharedString, result: Outcome, snapshot: &Snapshot) {
        let Some(attempt) = self.attempts.get_mut(key) else { return };
        let change = &attempt.change;
        attempt.result = Some(result);
        if result == Ok(NoticeSave::Saved) && let Some(after) = &snapshot.raw {
            if change.undo {
                self.undo = None;
            } else {
                let next = (key.clone(), Change { from: Arc::clone(after), target: change.original(), undo: true });
                self.older.extend(self.undo.replace(next));
            }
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
        if !self.loaded || self.at != NOTICES || self.notices.reading {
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
        if !self.loaded || self.at != NOTICES || self.notices.reading {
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
        let attempt = Attempt { change: change.clone(), result: None, confirmed };
        self.notices.revision += 1;
        self.notices.attempts.insert(key.clone(), attempt);
        if self.known.notices.check(&change).is_err() {
            self.notices.received(&key, Err(NoticeSaveError::Conflict), &self.known.notices);
            self.show_notice(&key, window, cx);
            return;
        }
        self.changes += 1;
        self.fill(window, cx);
        self.save(
            move |source| change.run(source),
            move |this, (result, latest), window, cx| {
                this.notices.received(&key, result, &latest);
                this.known.notices = latest;
                if this.at == NOTICES {
                    this.show_notice(&key, window, cx);
                }
                this.panels.look_again(&this.known, cx);
            },
            window,
            cx,
        );
    }

    fn show_notice(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let failed = self.notices.attempts.get(key).is_some_and(|attempt| matches!(attempt.result, Some(Err(_))));
        if failed && matches!(editor_focus(window, cx), EditorFocus::Control | EditorFocus::Floor | EditorFocus::Arrows) {
            let focus = cx.focus_handle();
            window.focus(&focus, cx);
            self.notices.focus = Some((key.into(), focus));
        }
        self.fill(window, cx);
        let decision = SharedString::from(format!("{RESOLVE}{key}"));
        if self.rows.contains(&decision) {
            let scroll = self.scroll.clone();
            self.form.update(cx, |form, cx| form.point(decision, Some(scroll), cx));
        }
    }
}
