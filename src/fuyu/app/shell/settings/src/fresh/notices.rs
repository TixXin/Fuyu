mod setting;
mod sources;
#[cfg(test)]
mod tests;

use std::collections::HashMap;

use app_kit::{
    Lang, Opt, Tone,
    form::{Control, Field, FormEvent, Section, Value},
    input::Limits,
};
use app_shell_core::arbiter::notices::{Mode, Notices};
use gpui::{Context, SharedString, Window};

pub(super) use self::setting::{MODE, PAUSED, SECONDS, SOURCE};
use self::setting::{MODES, STATES, Setting, enabled, mode_option, source_id, state_option};
use super::FreshSettings;
use crate::{NoticeSave, NoticeSaveError, Offer, Source, Word, pages::NOTICES};

const RELOAD: &str = "notices/reload";
const RESOLVE: &str = "resolve/";

#[derive(Default)]
pub(super) struct Snapshot {
    values: Notices,
    error: Option<String>,
    sources: Vec<Offer>,
    confirmed: bool,
}

impl Snapshot {
    pub(super) fn read(source: &dyn Source) -> Self {
        let (values, error) = source.notices();
        let confirmed = error.is_none();
        Self { values, error, sources: sources::available(source.notice_sources()), confirmed }
    }

    pub(super) fn index_sections(&self, lang: Lang) -> Vec<Section> {
        if !self.confirmed {
            return Vec::new();
        }
        make_sections(self, lang, true)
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
        pause.help = Word::NoticePaused.shared(lang);
    }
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
        by_source.hint = Word::NoticeEmpty.shared(lang);
    }
    vec![Section { fields: vec![pause], ..Section::default() }, style, by_source]
}

type Outcome = Result<NoticeSave, NoticeSaveError>;

struct Attempt {
    target: Setting,
    result: Option<Outcome>,
}

impl Attempt {
    fn feedback(&self, field: &mut Field, lang: Lang) -> Option<Field> {
        match self.result {
            None => field.blocked = Word::SavingSetting.shared(lang),
            Some(Ok(saved)) => {
                let message = match saved {
                    NoticeSave::Saved => Word::SavedSetting,
                    NoticeSave::Unchanged => Word::NoticeUnchanged,
                };
                field.help = if field.help.is_empty() {
                    message.shared(lang)
                } else {
                    format!("{} · {}", field.help, message.text(lang)).into()
                };
            }
            Some(Err(reason)) => return Some(self.decision(&field.key, reason, lang)),
        }
        None
    }

    fn decision(&self, key: &str, reason: NoticeSaveError, lang: Lang) -> Field {
        let title = match reason {
            NoticeSaveError::Conflict => Word::ChangedOutside,
            NoticeSaveError::WriteFailed => Word::NotSaved,
            NoticeSaveError::Unavailable => Word::NoticeUnavailable,
            NoticeSaveError::InvalidData => Word::NoticeInvalid,
        };
        let apply = if reason == NoticeSaveError::Conflict { Word::NoticeApply } else { Word::RetrySetting };
        let options = vec![Opt::new("keep", Word::NoticeKeep.shared(lang)), Opt::new("apply", apply.shared(lang))];
        let control = Control::Choice { options, value: SharedString::default(), cards: false };
        Field::new(format!("{RESOLVE}{key}"), title.shared(lang), control)
            .help(Word::NoticeWanted.text(lang).replace("{}", &self.target.label(lang)))
    }
}

#[derive(Default)]
pub(super) struct Page {
    attempts: HashMap<SharedString, Attempt>,
    reading: bool,
}

impl Page {
    fn invalid(&self) -> bool {
        self.attempts.values().any(|attempt| attempt.result == Some(Err(NoticeSaveError::InvalidData)))
    }

    pub(super) fn reloaded(&mut self, snapshot: &Snapshot) {
        if self.reading && snapshot.error.is_none() {
            self.attempts.retain(|_, attempt| attempt.result != Some(Err(NoticeSaveError::InvalidData)));
        }
        self.reading = false;
        self.reconcile(snapshot);
    }

    fn reconcile(&mut self, snapshot: &Snapshot) {
        if snapshot.error.is_none() {
            self.attempts.retain(|_, attempt| match attempt.result {
                Some(Ok(_)) => attempt.target.matches(&snapshot.values),
                Some(Err(NoticeSaveError::InvalidData)) | None => true,
                Some(Err(_)) => !attempt.target.matches(&snapshot.values),
            });
        }
    }

    fn received(&mut self, key: &str, result: Outcome, snapshot: &Snapshot) {
        if let Some(attempt) = self.attempts.get_mut(key) {
            let superseded = result.is_ok() && snapshot.error.is_none() && !attempt.target.matches(&snapshot.values);
            attempt.result = Some(if superseded { Err(NoticeSaveError::Conflict) } else { result });
        }
        self.reconcile(snapshot);
    }

    pub(super) fn sections(&self, snapshot: &Snapshot, lang: Lang) -> Vec<Section> {
        if self.invalid() {
            return vec![reload_section(Word::NoticeInvalid, self.reading, lang)];
        }
        if snapshot.error.is_some() {
            return vec![reload_section(Word::NoticeUnread, self.reading, lang)];
        }
        let mut groups = sections(snapshot, lang);
        if self.attempts.is_empty() {
            return groups;
        }
        for group in &mut groups {
            for mut field in std::mem::take(&mut group.fields) {
                let extra = self.attempts.get(&field.key).and_then(|attempt| attempt.feedback(&mut field, lang));
                group.fields.push(field);
                group.fields.extend(extra);
            }
        }
        groups
    }
}

impl FreshSettings {
    pub(super) fn notice_event(&mut self, event: &FormEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.loaded || self.at != NOTICES || self.notices.reading {
            return;
        }
        if self.known.notices.error.is_some() || self.notices.invalid() {
            if matches!(event, FormEvent::Press(key) if key == RELOAD) {
                self.notices.reading = true;
                self.fill(window, cx);
                self.reload(cx);
            }
            return;
        }
        let FormEvent::Change { key, value } = event else { return };
        if !self.rows.contains(key) {
            return;
        }
        if let Some(key) = key.strip_prefix(RESOLVE) {
            let Some(Attempt { target, result: Some(Err(_)) }) = self.notices.attempts.get(key) else { return };
            if matches!(value, Value::Text(pick) if pick == "apply") {
                self.save_notice(key.into(), target.clone(), window, cx);
            } else if matches!(value, Value::Text(pick) if pick == "keep") {
                self.notices.attempts.remove(key);
                self.fill(window, cx);
            }
        } else if let Some(target) = Setting::from_field(key, value, &self.known.notices) {
            self.save_notice(key.clone(), target, window, cx);
        } else {
            self.fill(window, cx);
        }
    }

    fn save_notice(&mut self, key: SharedString, target: Setting, window: &mut Window, cx: &mut Context<Self>) {
        if self.notices.attempts.get(&key).is_some_and(|attempt| attempt.result.is_none())
            || target.matches(&self.known.notices.values)
        {
            self.fill(window, cx);
            return;
        }
        let original = self.known.notices.values.clone();
        let edit = target.edit();
        self.changes += 1;
        self.notices.attempts.retain(|_, attempt| !matches!(attempt.result, Some(Ok(_))));
        self.notices.attempts.insert(key.clone(), Attempt { target, result: None });
        self.fill(window, cx);
        self.save(
            move |source| {
                let result = source.edit_notices(&original, &edit);
                let latest = matches!(result, Ok(_) | Err(NoticeSaveError::Conflict))
                    .then(|| Snapshot::read(source));
                (result, latest)
            },
            move |this, (result, latest), window, cx| {
                if let Some(snapshot) = latest {
                    this.known.notices = snapshot;
                }
                this.notices.received(&key, result, &this.known.notices);
                if this.at == NOTICES {
                    this.fill(window, cx);
                    let decision = SharedString::from(format!("{RESOLVE}{key}"));
                    if this.rows.contains(&decision) {
                        let scroll = this.scroll.clone();
                        this.form.update(cx, |form, cx| form.point(decision, Some(scroll), cx));
                    }
                }
                this.panels.look_again(&this.known, cx);
            },
            window,
            cx,
        );
    }
}
