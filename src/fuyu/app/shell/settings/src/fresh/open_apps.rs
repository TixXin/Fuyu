mod history;

use std::{rc::Rc, sync::Arc};

use app_kit::{
    Size, Theme,
    button::Button,
    form::{Control, Field, Section},
};
use app_shell_core::open::apps::cannot_add;
use app_shell_native::OpenApp;
use gpui::{AppContext, Context, IntoElement, ParentElement, SharedString, Styled, Task, WeakEntity, Window, div};

use super::{FreshSettings, try_update::TryUpdate};
use crate::{Word, row};

pub(super) const PAGE: &str = "yielding";

#[derive(Default)]
pub(super) struct OpenApps {
    list: Vec<OpenApp>,
    reading: Option<Task<()>>,
    epoch: u64,
    pending: Option<u64>,
    notice: Option<(u64, u64, List, history::Notice)>,
}

impl OpenApps {
    fn clear(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        self.reading = None;
        self.list.clear();
        self.notice = None;
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum List {
    Chosen,
    Never,
}

impl List {
    const ALL: [Self; 2] = [Self::Chosen, Self::Never];

    pub(super) fn from_key(key: &str) -> Option<Self> {
        match key {
            "island/scenes.apps" => Some(Self::Chosen),
            "island/scenes.never_fullscreen" => Some(Self::Never),
            _ => None,
        }
    }

    fn title(self, lang: app_kit::Lang) -> SharedString {
        row::say(match self {
            Self::Chosen => ("软件名单", "Apps"),
            Self::Never => ("这些程序不算全屏", "Never count these as full screen"),
        }, lang)
    }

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

    pub(super) fn apps_busy(&self) -> bool {
        self.at == PAGE && self.open_apps.pending.is_some()
    }

    pub(super) fn refresh_app_lists(&self, cx: &Context<Self>) {
        if self.at == PAGE && self.known.gestures.as_ref().is_some_and(|snapshot| {
            let scenes = &self.known.island.scenes;
            scenes.apps != snapshot.shown.scenes.apps || scenes.never_fullscreen != snapshot.shown.scenes.never_fullscreen
        }) {
            self.reload(cx);
        }
    }

    pub(super) fn apps_ready(&self, list: List) -> bool {
        self.at == PAGE && !self.apps_busy() && self.plugin_edit.has_read(self.reading.get())
            && self.rows.contains(&row::key(list.path()))
            && self.known.gestures.as_ref().is_some_and(|snapshot| {
                let scenes = &self.known.island.scenes;
                match list {
                    List::Chosen => scenes.apps == snapshot.shown.scenes.apps,
                    List::Never => scenes.never_fullscreen == snapshot.shown.scenes.never_fullscreen,
                }
            })
    }

    fn available(&self, list: List, app: &OpenApp) -> bool {
        let scenes = &self.known.island.scenes;
        match list {
            List::Chosen => cannot_add(&scenes.apps, &app.process).is_none(),
            List::Never => cannot_add(&scenes.never_fullscreen, &app.process).is_none(),
        }
    }

    fn offer_stamp(&self) -> (u64, u64, u64, u64) {
        (self.open_apps.epoch, self.reading.get(), self.known.stamp, self.changes)
    }

    fn offered_apps(&self, list: List, lang: app_kit::Lang) -> Option<Field> {
        let stamp = self.offer_stamp();
        let busy = self.apps_busy();
        let mut seen = std::collections::HashSet::new();
        let rest: Vec<OpenApp> = self.open_apps.list.iter().filter(|app| {
            let process = app_shell_core::open::apps::process_name(&app.process).to_lowercase();
            self.available(list, app) && seen.insert(process.strip_suffix(".exe").unwrap_or(&process).to_owned())
        }).cloned().collect();
        if rest.is_empty() {
            return None;
        }
        let back: WeakEntity<Self> = self.panels.back.clone();
        let draw = move |_: &mut Window, cx: &mut gpui::App| {
            let theme = Theme::of(cx);
            let chips = rest.iter().map(|app| {
                let (this, picked) = (back.clone(), app.clone());
                Button::new(SharedString::from(format!("offer/{}/{stamp:?}/{}", list.path(), app.process)),
                    format!("{} · {}", app.name, app.process))
                    .icon("plus").disabled(busy)
                    .size(Size::S)
                    .name(format!("{} · {} · {} · {}", list.title(lang), Word::AppsAdd.text(lang), app.name, app.process))
                    .on_press(move |window, cx| {
                        let _ = this.update(cx, |this, cx| {
                            if stamp != this.offer_stamp() || !this.available(list, &picked)
                                || !this.open_apps.list.iter().any(|item| item.process == picked.process && item.name == picked.name)
                            {
                                return;
                            }
                            this.edit_apps(list, |snapshot, key| {
                                crate::AppListEdit::add(snapshot, key, &picked.process, &picked.name)
                            }, window, cx);
                        });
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
                let Some(at) = section.fields.iter().position(|field| field.key == key) else { continue };
                if let Some((serial, stamp, target, message)) = self.open_apps.notice
                    && serial == self.changes && stamp == self.known.stamp && target == list
                {
                    section.fields[at].help = message.text(lang);
                }
                if self.apps_busy() {
                    section.fields[at].help = SharedString::default();
                    section.fields[at].blocked = if self.open_apps.notice.is_some_and(|(_, _, target, _)| target == list) {
                        history::Notice::Waiting.text(lang)
                    } else {
                        row::say(("请等另一份名单保存完", "Wait for the other list to save."), lang)
                    };
                }
                if let Some(field) = self.offered_apps(list, lang) {
                    section.fields.insert(at + 1, field);
                }
            }
        }
    }
}
