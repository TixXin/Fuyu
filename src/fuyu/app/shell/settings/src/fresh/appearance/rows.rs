use app_kit::{
    Tone,
    form::{Control, Field, Section},
};
use app_shell_core::settings::Material;
use gpui::SharedString;

use super::{Lang, Page, Snapshot, Word, ACCENT, FONT, FOLLOW, IDLE, RELOAD, SECONDS, TARGET, blocked_by};
use crate::{fresh::pages::moved, LookError, LookSnapshot, look, row::say};

const SCALE: &str = "look/font_scale";
const SHADE: &str = "look/shade";

fn reload(key: SharedString, title: SharedString, lang: Lang, reading: bool) -> Field {
    let button = Control::Button { label: Word::ReadAgain.shared(lang), tone: Tone::Accent, confirm: None };
    let mut field = Field::new(key, title, button);
    if reading {
        field.help = Word::ReadingSetting.shared(lang);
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
    let mut fade = Section { title: say(("渐透细调", "Fine-tune the fade"), lang), ..Section::default() };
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
                _ if key.starts_with(look::FADE) => fade.fields.push(field),
                "look/material" | "look/opacity" | "look/island_opacity" | IDLE | SECONDS | TARGET => {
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
    vec![fade, colors, text, opacity]
}

fn on_page(mut groups: Vec<Section>, page: &str) -> Vec<Section> {
    for group in &mut groups {
        group.fields.retain(|field| moved(&field.key) == Some(page));
    }
    groups.retain(|group| !group.fields.is_empty());
    groups
}

fn gate(field: &mut Field, snapshot: &LookSnapshot, lang: Lang) {
    match blocked_by(snapshot, &field.key) {
        Ok(None) => {}
        Ok(Some(FOLLOW)) => field.blocked = Word::LookAccentFirst.shared(lang),
        Ok(Some(look::FADE)) => field.blocked = say(("先选一种渐透", "Pick a fade first"), lang),
        Ok(Some(_)) => field.blocked = Word::LookIdleFirst.shared(lang),
        Err(_) => field.blocked = Word::ReadFailed.shared(lang),
    }
}

fn idle_details(group: &mut Section, snapshot: &LookSnapshot, lang: Lang) {
    let control = |key: &str| group.fields.iter()
        .find(|field| field.key == key && field.blocked.is_empty()).map(|field| &field.control);
    let (Some(Control::Toggle(on)), Some(Control::Number { .. }),
        Some(Control::Slider { unit, .. })) = (control(IDLE), control(SECONDS), control(TARGET))
    else { return };
    let settings = snapshot.settings();
    let delay = format!("{}{}", settings.idle_dim_seconds, Word::NoticeSeconds.text(lang));
    let ratio = settings.idle_dim_opacity;
    let places = ratio.to_string().split_once('.').map_or(0, |(_, digits)| digits.len().saturating_sub(2));
    let target = format!("{:.*}{unit}", places, ratio * 100.0);
    if *on {
        for field in &mut group.fields {
            let exact = match field.key.as_ref() {
                SECONDS if settings.idle_dim_seconds.fract() != 0.0 => &delay,
                TARGET if places > 0 => &target,
                _ => continue,
            };
            field.help = Word::CurrentSetting.text(lang).replace("{}", exact).into();
        }
        return;
    }
    group.fields.retain(|field| !matches!(field.key.as_ref(), SECONDS | TARGET));
    if let Some(idle) = group.fields.iter_mut().find(|field| field.key == IDLE) {
        idle.help = Word::LookIdleOff.text(lang).replacen("{}", &delay, 1).replace("{}", &target).into();
    }
}

impl Snapshot {
    pub(in crate::fresh) fn index_sections(&self, page: &str, lang: Lang) -> Vec<Section> {
        let Ok(snapshot) = &self.raw else { return Vec::new() };
        let mut groups = on_page(grouped(snapshot, &[], lang), page);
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
    #[cfg(test)]
    pub(in crate::fresh) fn sections(&self, shown: &Snapshot, page: &str, lang: Lang) -> Vec<Section> {
        self.build_sections(shown, page, lang, false)
    }

    pub(in crate::fresh) fn brief_sections(&self, shown: &Snapshot, page: &str, lang: Lang) -> Vec<Section> {
        self.build_sections(shown, page, lang, true)
    }

    fn build_sections(&self, shown: &Snapshot, page: &str, lang: Lang, brief: bool) -> Vec<Section> {
        let snapshot = match &shown.raw {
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
        let mut groups = on_page(grouped(snapshot, fonts, lang), page);
        let now = snapshot.settings();
        let is_solid = now.material() == Material::Solid;
        for group in &mut groups {
            if brief {
                group.hint = SharedString::default();
            }
            group.fields.retain(|field| match field.key.as_ref() {
                look::MATERIAL | look::FADE => false,
                key if key.starts_with(look::FADE) => now.fade || !field.blocked.is_empty(),
                "look/opacity" => !is_solid || !field.blocked.is_empty(),
                _ => true,
            });
            if brief {
                for field in &mut group.fields {
                    if !matches!(field.key.as_ref(), "look/base" | "look/ink") {
                        field.help = SharedString::default();
                    }
                }
            }
            idle_details(group, snapshot, lang);
            for field in &mut group.fields {
                if !field.blocked.is_empty() {
                    let hint = if self.reading.get() { Word::ReadingSetting } else { Word::LookInvalid };
                    *field = reload(field.key.clone(), field.title.clone(), lang, self.reading.get())
                        .help(hint.shared(lang));
                    continue;
                }
                gate(field, snapshot, lang);
                match field.key.as_ref() {
                    SHADE if shown.shown.base.is_some() => field.help = Word::LookOverride.shared(lang),
                    FONT if self.fonts.is_none() => field.blocked = Word::ReadingSetting.shared(lang),
                    FONT => {
                        if let Some(name) = &shown.shown.font && !fonts.contains(name) {
                            field.help = Word::LookFontMissing.text(lang).replace("{}", name).into();
                        }
                    }
                    FOLLOW if shown.shown.accent_from_system && self.comfort.is_some_and(|c| c.accent.is_none()) => {
                        field.help = Word::LookAccentFallback.shared(lang);
                    }
                    "look/opacity" if self.comfort.is_some_and(|c| c.less_see_through) => {
                        group.hint = Word::LookSolid.shared(lang);
                    }
                    _ => {}
                }
                if self.reading.get() {
                    field.blocked = Word::ReadingSetting.shared(lang);
                } else if self.pending_change(&field.key) {
                    field.blocked = Word::SavingSetting.shared(lang);
                }
                let at_default = match field.key.as_ref() {
                    SECONDS | TARGET => snapshot.changed(&field.key) == Ok(false),
                    _ => !field.changed(),
                };
                if field.blocked.is_empty() && at_default && snapshot.is_explicit(&field.key) == Ok(true) {
                    let hint = say(("已指定此值。还原后跟随默认设置。", "Value set manually. Reset to follow the default."), lang);
                    field.help = if field.help.is_empty() { hint } else { format!("{}\n{hint}", field.help).into() };
                }
            }
        }
        groups.retain(|group| !group.fields.is_empty());
        groups
    }
}
