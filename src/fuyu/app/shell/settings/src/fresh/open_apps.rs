use std::{rc::Rc, sync::Arc};

use app_kit::{
    Size, Theme,
    button::Button,
    form::{Control, Field, Section, Value},
};
use app_shell_core::open::apps::{add, find};
use app_shell_native::OpenApp;
use gpui::{AppContext, Context, IntoElement, ParentElement, SharedString, Styled, Task, WeakEntity, Window, div};

use super::{FreshSettings, before::Before, kept::read, try_update::TryUpdate};
use crate::{Word, row};

pub(super) const PAGE: &str = "yielding";

#[derive(Default)]
pub(super) struct OpenApps {
    list: Vec<OpenApp>,
    reading: Option<Task<()>>,
    epoch: u64,
}

impl OpenApps {
    fn clear(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        self.reading = None;
        self.list.clear();
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum List {
    Chosen,
    Never,
}

impl List {
    const ALL: [Self; 2] = [Self::Chosen, Self::Never];

    const fn path(self) -> &'static str {
        match self {
            Self::Chosen => "scenes.apps",
            Self::Never => "scenes.never_fullscreen",
        }
    }
}

impl FreshSettings {
    pub(super) fn look_at_apps(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.at != PAGE {
            self.open_apps.clear();
            return;
        }
        self.open_apps.epoch = self.open_apps.epoch.wrapping_add(1);
        let epoch = self.open_apps.epoch;
        let source = Arc::clone(&self.source);
        let task = cx.spawn_in(window, async move |this, cx| {
            let apps = cx.background_spawn(async move { source.open_apps() }).await;
            this.try_update_in(cx, |this, window, cx| {
                if this.at != PAGE || this.open_apps.epoch != epoch {
                    return;
                }
                this.open_apps.reading = None;
                this.open_apps.list = apps;
                this.fill(window, cx);
                cx.notify();
            });
        });
        self.open_apps.reading = Some(task);
    }

    fn add_app(&mut self, list: List, app: OpenApp, window: &mut Window, cx: &mut Context<Self>) {
        let scenes = &mut self.known.island.scenes;
        let names = match list {
            List::Chosen => {
                let names = scenes.apps.iter().map(|app| app.process.clone().into()).collect();
                scenes.apps = add(&scenes.apps, &app.process, &app.name);
                names
            }
            List::Never => {
                let names = scenes.never_fullscreen.iter().map(|app| app.process.clone().into()).collect();
                scenes.never_fullscreen = add(&scenes.never_fullscreen, &app.process, &app.name);
                names
            }
        };
        let title = app.name.clone();
        self.tell(move |source| {
            let mut now = read(source.island())?;
            match list {
                List::Chosen => now.scenes.apps = add(&now.scenes.apps, &app.process, &app.name),
                List::Never => now.scenes.never_fullscreen = add(&now.scenes.never_fullscreen, &app.process, &app.name),
            }
            source.set_island(&now)
        }, window, cx);
        self.remember(row::key(list.path()), title.into(), Some(Before::Value(Value::Many(names))), cx);
    }

    fn offered_apps(&self, list: List, lang: app_kit::Lang) -> Option<Field> {
        let scenes = &self.known.island.scenes;
        let rest: Vec<OpenApp> = self.open_apps.list.iter().filter(|app| match list {
            List::Chosen => find(&scenes.apps, &app.process).is_none(),
            List::Never => find(&scenes.never_fullscreen, &app.process).is_none(),
        }).cloned().collect();
        if rest.is_empty() {
            return None;
        }
        let back: WeakEntity<Self> = self.panels.back.clone();
        let draw = move |_: &mut Window, cx: &mut gpui::App| {
            let theme = Theme::of(cx);
            let chips = rest.iter().map(|app| {
                let (this, picked) = (back.clone(), app.clone());
                Button::new(SharedString::from(app.process.clone()), app.name.clone())
                    .icon("plus")
                    .size(Size::S)
                    .name(format!("{} · {}", Word::AppsAdd.text(lang), app.name))
                    .on_press(move |window, cx| {
                        let _ = this.update(cx, |this, cx| this.add_app(list, picked.clone(), window, cx));
                    })
            });
            div().w_full().flex().flex_wrap().gap(theme.space(Size::S)).children(chips).into_any_element()
        };
        Some(Field::new(format!("open-apps/{}", list.path()), Word::AppsOpen.shared(lang), Control::Custom(Rc::new(draw))).help(Word::AppsHelp.shared(lang)))
    }

    pub(super) fn offer_apps(&self, sections: &mut [Section], lang: app_kit::Lang) {
        for list in List::ALL {
            let key = row::key(list.path());
            for section in &mut *sections {
                if let Some(at) = section.fields.iter().position(|field| field.key == key)
                    && let Some(field) = self.offered_apps(list, lang)
                {
                    section.fields.insert(at + 1, field);
                }
            }
        }
    }
}
