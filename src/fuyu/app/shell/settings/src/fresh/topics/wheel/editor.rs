use std::rc::Rc;

use app_kit::{
    Draw, Lang, Tone, choice::Choice,
    form::{Control, Field, Section},
};
use gpui::IntoElement;

use super::{
    Conflict, Context, FreshSettings, HEADER, Invalid, IslandError, Known, MODIFIER, SharedString,
    Stage, Theme, Unavailable, Value, Window, Word, checked, handles, pages,
};
use crate::row::{Say, say};

const SCROLL: Say = ("在页头滚动翻页", "Scroll on the header to turn pages");
const HOLD: Say = ("按住按键滚动翻页", "Hold a key and scroll to turn pages");
const SCROLL_HELP: Say = (
    "不按修饰键，在面板页头滚动。触控板横滑可另设。",
    "Scroll over the header without a modifier key. Set sideways trackpad swipes separately.",
);
const HOLD_HELP: Say = if cfg!(target_os = "macos") {
    (
        "按住所选键，在展开面板内滚动。选 Control 时也可按 Command。",
        "Hold the key and scroll anywhere on the open panel. Command also works for Control.",
    )
} else {
    (
        "按住所选键，在展开面板内滚动。选 Ctrl 时也可按 Win。",
        "Hold the key and scroll anywhere on the open panel. The Windows key also works for Ctrl.",
    )
};

pub(in crate::fresh) const SEARCH: [(&str, Say, &[&str]); 2] = [
    (HEADER, SCROLL, &[
        "页头滚轮切页", "页头滚轮翻页", "滚轮换页", "wheelSwitchPage",
        "Scroll header to switch pages", "mouse wheel", "header wheel",
    ]),
    (MODIFIER, HOLD, &[
        "修饰键 + 滚轮切页", "修饰键+滚轮切页", "修饰键滚轮翻页", "按键滚轮切页", "组合键滚轮翻页",
        "panelWheelSwitchModifiers",
        "Modifier + wheel to switch pages", "wheel modifier", "modifier wheel", "hold and scroll",
    ]),
];

pub(in crate::fresh) fn title(key: &str, lang: Lang) -> SharedString {
    say(if key == HEADER { SCROLL } else { HOLD }, lang)
}

pub(in crate::fresh) fn sidebar_title(key: &str, lang: Lang) -> SharedString {
    say(if key == HEADER { (SCROLL.0, "Header scrolling") } else { (HOLD.0, "Key + scroll") }, lang)
}

pub(super) fn reason(error: IslandError, lang: Lang) -> SharedString {
    let words = match error {
        Conflict => ("这项设置已变，已保留现值。请重新读取后再改。", "This setting changed. The current value was kept. Reload before editing."),
        Invalid => ("无法识别原值，已保留。请重新读取后再改。", "Unrecognized value. It was kept. Reload before editing."),
        Unavailable => ("没读到原值，暂时不能改。请重新读取。", "The original value is unavailable. Reload to edit."),
        _ => ("无法确认是否保存。请重新读取后核对。", "Couldn’t confirm the save. Reload to check the value."),
    };
    say(words, lang)
}

pub(in crate::fresh) fn describe(section: &mut Section, known: &Known, lang: Lang) {
    for field in section.fields.iter_mut().filter(|field| handles(&field.key)) {
        field.title = title(&field.key, lang);
        field.help = say(if field.key == HEADER { SCROLL_HELP } else { HOLD_HELP }, lang);
        if let Err(error) = checked(known, &field.key) {
            field.default = None;
            field.blocked = reason(error, lang);
            field.control = Control::Status { text: Word::BarReviewOnly.shared(lang), tone: Tone::Warn };
        } else if let Control::Choice { options, .. } = &mut field.control {
            for option in options {
                match option.id.as_ref() {
                    "off" => option.label = say(("关", "Off"), lang),
                    "alt" if cfg!(target_os = "macos") => option.label = "Option".into(),
                    "ctrl" if cfg!(target_os = "macos") => option.label = "Control".into(),
                    _ => {}
                }
            }
        }
    }
}

impl FreshSettings {
    pub(in crate::fresh::topics) fn watch_wheel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.topics.wheel.watch = Some(cx.observe_in(&self.form, window, |this, form, window, cx| {
            if this.at == pages::GESTURES && form == this.form && form.read(cx).value(MODIFIER).is_some() {
                this.show_wheel(window, cx);
            }
        }));
        self.show_wheel(window, cx);
    }

    pub(super) fn show_wheel(&self, window: &mut Window, cx: &mut Context<Self>) {
        let theme = Theme::of(cx);
        let Some(mut spec) = self.topic_spec(&theme) else { return };
        self.bind_wheel(&mut spec.sections, theme.lang, self.is_narrow(window, cx));
        let ready = spec.sections.iter().flat_map(|section| &section.fields)
            .any(|field| field.key == MODIFIER && field.control.value().is_none());
        if ready {
            self.form.update(cx, |form, cx| form.respec(spec, window, cx));
        }
    }

    fn bind_wheel(&self, sections: &mut [Section], lang: Lang, narrow: bool) {
        for section in sections {
            describe(section, &self.known, lang);
            for field in section.fields.iter_mut().filter(|field| handles(&field.key)) {
                if !field.blocked.is_empty() {
                    continue;
                }
                if self.topics.wheel.pending.contains_key(&field.key) {
                    field.title = format!("{} · {}", field.title, Word::SavingSetting.text(lang)).into();
                } else if let Some(done) = self.topics.done.as_ref()
                    && done.key == field.key && done.stage == Stage::Saved && self.problem.is_none()
                {
                    let message = if checked(&self.known, &field.key).is_ok_and(|(_, value)| value == done.wheel) {
                        if done.undone { Word::UndoneSetting } else { Word::SavedSetting }
                    } else {
                        Word::ChangedOutside
                    };
                    field.title = format!("{} · {}", field.title, message.text(lang)).into();
                }
                if field.key == MODIFIER {
                    field.beside = !narrow && !cfg!(target_os = "macos");
                    self.wheel_choice(field, lang);
                }
            }
        }
    }

    fn wheel_choice(&self, field: &mut Field, lang: Lang) {
        let Control::Choice { options, value, .. } = field.control.clone() else { return };
        let Ok((_, before)) = checked(&self.known, &field.key) else { return };
        let owner = self.panels.back.clone();
        let visit = self.topics.wheel.visit;
        let key = field.key.clone();
        let choose = Rc::new(move |value: Value, window: &mut Window, cx: &mut gpui::App| {
            let _ = owner.update(cx, |this, cx| {
                if this.topics.wheel.visit != visit || !this.shows_wheel(&key) {
                    return;
                }
                if !checked(&this.known, &key).is_ok_and(|(_, current)| current == before) {
                    return this.wheel_problem(&key, false, Conflict, cx);
                }
                this.choose_wheel(&key, &value, window, cx);
            });
        });
        let pick = Rc::clone(&choose);
        let name = field.title.clone();
        let draw: Draw = Rc::new(move |_, _| {
            let pick = Rc::clone(&pick);
            Choice::new("control", name.clone(), options.clone())
                .picked([value.clone()])
                .on_pick(move |picks, window, cx| {
                    if let Some(id) = picks.into_iter().next() {
                        pick(Value::Text(id), window, cx);
                    }
                })
                .into_any_element()
        });
        field.control = if field.changed() && let Some(usual) = field.default.clone() {
            let explain = field.turn(lang).unwrap_or_default().into();
            let reset = Rc::new(move |window: &mut Window, cx: &mut gpui::App| choose(usual.clone(), window, cx));
            Control::CustomEditor { draw, reset, explain }
        } else {
            field.default = None;
            Control::Custom(draw)
        };
    }
}
