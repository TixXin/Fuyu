use app_kit::{
    Size, Theme, Tone,
    button::Button,
    form::Value,
    stack::{Fill, Stack},
    text::Text,
};
use app_shell_core::open::apps::{add, find};
use app_shell_native::OpenApp;
use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, Window, div};

use super::{FreshSettings, before::Before, body::headed};
use crate::{Word, row};

pub(super) const PAGE: &str = "yielding";
const LIST: &str = "scenes.apps";

impl FreshSettings {
    pub(super) fn look_at_apps(&mut self) {
        self.open_apps = if self.at == PAGE { self.source.open_apps() } else { Vec::new() };
    }

    fn add_app(&mut self, app: OpenApp, window: &mut Window, cx: &mut Context<Self>) {
        let apps = &mut self.known.island.scenes.apps;
        let names = apps.iter().map(|app| app.process.clone().into()).collect();
        *apps = add(apps, &app.process, &app.name);
        let title = app.name.clone();
        self.tell(move |source| {
            let (mut now, trouble) = source.island();
            if let Some(why) = trouble {
                return Err(why);
            }
            now.scenes.apps = add(&now.scenes.apps, &app.process, &app.name);
            source.set_island(&now).map(|_| ())
        }, window, cx);
        self.remember(row::key(LIST), title.into(), Some(Before::Value(Value::Many(names))), cx);
    }

    pub(super) fn apps_card(&self, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let lang = theme.lang;
        let listed = &self.known.island.scenes.apps;
        let rest: Vec<&OpenApp> = self.open_apps.iter().filter(|app| find(listed, &app.process).is_none()).collect();
        if rest.is_empty() {
            return None;
        }
        let chips = rest.into_iter().map(|app| {
            let (this, picked) = (cx.weak_entity(), app.clone());
            Button::new(SharedString::from(app.process.clone()), app.name.clone())
                .icon("plus")
                .size(Size::S)
                .name(format!("{} · {}", Word::AppsAdd.text(lang), app.name))
                .on_press(move |window, cx| {
                    let _ = this.update(cx, |this, cx| this.add_app(picked.clone(), window, cx));
                })
        });
        let card = Stack::new("open-apps").fill(Fill::Card).padded(Size::L).gap(Size::M)
            .child(Text::plain("help", Word::AppsHelp.shared(lang)).size(Size::S).paint(Tone::Dim))
            .child(div().w_full().flex().flex_wrap().gap(theme.space(Size::S)).children(chips));
        Some(headed(Word::AppsOpen.shared(lang), card, theme).into_any_element())
    }
}
