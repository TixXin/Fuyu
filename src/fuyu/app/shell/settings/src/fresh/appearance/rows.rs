use app_kit::{
    Tone,
    form::{Control, Field, Section, Value},
};
use gpui::SharedString;

use super::{Lang, Page, Snapshot, Word, ACCENT, FONT, FOLLOW, IDLE, RELOAD, SECONDS, TARGET, prerequisite};
use crate::{LookError, LookSnapshot, row::say};

const SCALE: &str = "look/font_scale";
const SHADE: &str = "look/shade";

fn reload(key: SharedString, title: SharedString, lang: Lang, reading: bool) -> Field {
    let button = Control::Button { label: Word::ReadAgain.shared(lang), tone: Tone::Accent, confirm: None };
    let mut field = Field::new(key, title, button);
    if reading {
        field.blocked = Word::ReadingSetting.shared(lang);
    }
    field
}

fn grouped(snapshot: &LookSnapshot, fonts: &[String], lang: Lang) -> Vec<Section> {
    let mut text = Section::default();
    let mut colors = Section {
        title: Word::LookColors.shared(lang),
        hint: Word::LookGround.shared(lang),
        ..Section::default()
    };
    let mut opacity = Section { title: Word::LookOpacity.shared(lang), ..Section::default() };
    for group in snapshot.sections(fonts, lang) {
        for mut field in group.fields {
            let key = field.key.clone();
            match key.as_ref() {
                SCALE | FONT => {
                    text.title = group.title.clone();
                    field.help = SharedString::default();
                    text.fields.push(field);
                }
                SHADE => {
                    field.title = Word::LookShade.shared(lang);
                    if let Control::Choice { options, value, .. } = field.control {
                        field.control = Control::Select { options, value, search: false };
                    }
                    colors.fields.push(field);
                }
                FOLLOW | ACCENT | "look/base" | "look/ink" => {
                    field.help = SharedString::default();
                    match key.as_ref() {
                        FOLLOW => field.title = Word::LookFollow.shared(lang),
                        ACCENT => field.title = Word::LookAccent.shared(lang),
                        "look/base" if field.changed() => field.help = Word::LookBase.shared(lang),
                        "look/ink" if field.changed() => field.help = Word::LookInk.shared(lang),
                        _ => {}
                    }
                    colors.fields.push(field);
                }
                "look/opacity" | "look/island_opacity" | IDLE | SECONDS | TARGET => {
                    match key.as_ref() {
                        SECONDS => field.title = Word::LookDelay.shared(lang),
                        TARGET => field.title = Word::LookTarget.shared(lang),
                        _ => {}
                    }
                    opacity.fields.push(field);
                }
                _ => {}
            }
        }
    }
    text.fields.sort_by_key(|field| field.key != SCALE);
    vec![text, colors, opacity]
}

fn gate(field: &mut Field, snapshot: &LookSnapshot, lang: Lang) {
    if let Some(key) = prerequisite(&field.key) {
        match snapshot.value(key) {
            Ok(Value::Flag(true)) if key == FOLLOW => field.blocked = Word::LookAccentFirst.shared(lang),
            Ok(Value::Flag(false)) if key == IDLE => field.blocked = Word::LookIdleFirst.shared(lang),
            Err(_) => field.blocked = Word::ReadFailed.shared(lang),
            _ => {}
        }
    }
}

fn fold_idle(group: &mut Section, lang: Lang) {
    let control = |key: &str| group.fields.iter()
        .find(|field| field.key == key && field.blocked.is_empty()).map(|field| &field.control);
    let (Some(Control::Toggle(false)), Some(Control::Number { value: seconds, .. }),
        Some(Control::Slider { value, unit, .. })) = (control(IDLE), control(SECONDS), control(TARGET))
    else { return };
    let delay = format!("{seconds}{}", Word::NoticeSeconds.text(lang));
    let target = format!("{value}{unit}");
    group.fields.retain(|field| !matches!(field.key.as_ref(), SECONDS | TARGET));
    if let Some(idle) = group.fields.iter_mut().find(|field| field.key == IDLE) {
        idle.help = Word::LookIdleOff.text(lang).replacen("{}", &delay, 1).replace("{}", &target).into();
    }
}

impl Snapshot {
    pub(in crate::fresh) fn index_sections(&self, lang: Lang) -> Vec<Section> {
        let Ok(snapshot) = &self.raw else { return Vec::new() };
        let mut groups = grouped(snapshot, &[], lang);
        for group in &mut groups {
            group.fields.retain_mut(|field| {
                if !field.blocked.is_empty() {
                    return false;
                }
                gate(field, snapshot, lang);
                true
            });
        }
        groups
    }

    pub(super) fn field(&self, key: &str, lang: Lang) -> Option<Field> {
        grouped(self.raw.as_ref().ok()?, &[], lang).into_iter()
            .flat_map(|group| group.fields).find(|field| field.key == key)
    }
}

impl Page {
    pub(in crate::fresh) fn sections(&self, look: &Snapshot, lang: Lang) -> Vec<Section> {
        let snapshot = match &look.raw {
            Ok(snapshot) => snapshot,
            Err(error) => {
                let title = match error {
                    LookError::Unavailable => Word::LookUnavailable,
                    _ => Word::LookUnread,
                };
                let field = reload(RELOAD.into(), title.shared(lang), lang, self.reading.get());
                return vec![Section { fields: vec![field], ..Section::default() }];
            }
        };
        let fonts = self.fonts.as_deref().unwrap_or_default();
        let mut groups = grouped(snapshot, fonts, lang);
        for group in &mut groups {
            fold_idle(group, lang);
            for field in &mut group.fields {
                if !field.blocked.is_empty() {
                    *field = reload(field.key.clone(), field.title.clone(), lang, self.reading.get())
                        .help(Word::LookInvalid.shared(lang));
                    continue;
                }
                gate(field, snapshot, lang);
                match field.key.as_ref() {
                    SHADE if look.shown.base.is_some() => field.help = Word::LookOverride.shared(lang),
                    FONT if self.fonts.is_none() => field.blocked = Word::ReadingSetting.shared(lang),
                    FONT => {
                        if let Some(name) = &look.shown.font && !fonts.contains(name) {
                            field.help = Word::LookFontMissing.text(lang).replace("{}", name).into();
                        }
                    }
                    FOLLOW if look.shown.accent_from_system && self.comfort.is_some_and(|c| c.accent.is_none()) => {
                        field.help = Word::LookAccentFallback.shared(lang);
                    }
                    "look/opacity" if self.comfort.is_some_and(|c| c.less_see_through) => {
                        group.hint = Word::LookSolid.shared(lang);
                    }
                    _ => {}
                }
                if self.reading.get() {
                    field.blocked = Word::ReadingSetting.shared(lang);
                } else if self.pending.contains(&field.key) || prerequisite(&field.key).is_some_and(|key| self.pending.contains(key)) {
                    field.blocked = Word::SavingSetting.shared(lang);
                }
                if field.blocked.is_empty() && !field.changed() && snapshot.is_explicit(&field.key) == Ok(true) {
                    let hint = say(("已指定此值。还原后跟随默认设置。", "Value set manually. Reset to follow the default."), lang);
                    field.help = if field.help.is_empty() { hint } else { format!("{}\n{hint}", field.help).into() };
                }
            }
        }
        groups
    }
}
