use app_kit::{
    Lang, Theme,
    badge::Keys,
    context_menu::{MenuGroup, MenuItem, MenuSpec},
};
use app_shell_core::board::{
    size::WidgetSize,
    target::{nudged, to_page},
};
use gpui::{Bounds, Context, Pixels, SharedString, Window};

use super::{
    Board, BoardDeed,
    words::{Word, size},
};

const SEARCH_FROM: usize = 9;

fn item(id: &'static str, icon: &'static str, word: Word, lang: Lang) -> MenuItem {
    MenuItem::new(id, word.shared(lang)).icon(icon)
}

fn ids(key: &str) -> Option<(&str, &str)> {
    let (length, pair) = key.split_once(':')?;
    pair.split_at_checked(length.parse().ok()?)
}

impl Board {
    fn addable(&self) -> MenuGroup {
        let kinds = self.kinds.iter();
        MenuGroup::new(
            kinds
                .map(|kind| {
                    let id = format!("add:{}:{}{}", kind.plugin.len(), kind.plugin, kind.widget);
                    MenuItem::new(id, kind.title.clone())
                        .icon(kind.icon.clone())
                        .hint(kind.maker.clone())
                        .disabled(self.layout.is_full())
                })
                .collect(),
        )
    }

    fn for_widget(&self, id: &str, lang: Lang) -> Vec<MenuGroup> {
        let Some(shown) = self.layout.item(id) else {
            return Vec::new();
        };
        let mut groups = Vec::new();
        let offered = self.sizes_of(id);
        if offered.len() > 1 {
            let sizes = WidgetSize::ALL
                .into_iter()
                .filter(|size| offered.contains(size));
            let sizes = sizes.map(|one| {
                let label = size((one.columns(), one.rows()));
                MenuItem::new(format!("size:{}", one.name()), label).checked(one == shown.size)
            });
            groups.push(MenuGroup::titled(Word::Size.shared(lang), sizes.collect()));
        }
        if self.is_editing {
            let grid = self.grid();
            let moves = [
                ("earlier", "arrow-left", Word::Earlier, "Alt+Left"),
                ("later", "arrow-right", Word::Later, "Alt+Right"),
                ("page-back", "chevrons-left", Word::PageBack, "Alt+PageUp"),
                ("page-on", "chevrons-right", Word::PageOn, "Alt+PageDown"),
            ];
            let moves = moves.into_iter().map(|(name, icon, word, keys)| {
                let forward = matches!(name, "later" | "page-on");
                let to = if name.starts_with("page") {
                    to_page(&self.layout, id, forward, grid)
                } else {
                    nudged(&self.layout, id, forward, grid)
                };
                item(name, icon, word, lang)
                    .shortcut(Keys::in_window(keys).shown())
                    .disabled(to.is_none())
            });
            groups.push(MenuGroup::titled(Word::Order.shared(lang), moves.collect()));
        }
        let mut last = Vec::new();
        if self.kind_of(id).is_some_and(|kind| kind.settings) {
            last.push(item("settings", "settings-2", Word::Settings, lang));
        }
        if self.is_editing {
            last.push(
                item("remove", "trash-2", Word::Remove, lang)
                    .shortcut(Keys::in_window("Delete").shown())
                    .danger(),
            );
        }
        if !last.is_empty() {
            groups.push(MenuGroup::new(last));
        }
        groups
    }

    pub(super) fn open_menu(
        &mut self,
        id: Option<&str>,
        place: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = self.menu().cloned() else {
            return;
        };
        let lang = Theme::of(cx).lang;
        let mut groups = id.map(|id| self.for_widget(id, lang)).unwrap_or_default();
        let mut whole = Vec::new();
        if !self.kinds.is_empty() {
            whole.push(item("add", "plus", Word::Add, lang).inside(vec![self.addable()]));
        }
        whole.push(if self.is_editing {
            item("done", "check", Word::Done, lang)
        } else {
            item("edit", "layout-grid", Word::Edit, lang)
        });
        groups.push(MenuGroup::new(whole));
        let name = id.map_or_else(|| Word::Board.shared(lang), |id| self.name_of(id));
        self.menu_for = id.map(str::to_owned);
        let spec = MenuSpec::new(name, groups);
        menu.update(cx, |menu, cx| menu.open(spec, place, window, cx));
    }

    pub(super) fn open_adding(
        &mut self,
        place: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = self.menu().cloned() else {
            return;
        };
        let mut spec = MenuSpec::new(Word::Add.shared(Theme::of(cx).lang), vec![self.addable()]);
        spec.search = self.kinds.len() >= SEARCH_FROM;
        self.menu_for = None;
        menu.update(cx, |menu, cx| menu.toggle(spec, place, window, cx));
    }

    pub(super) fn picked(
        &mut self,
        picked: &SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_picture() {
            return;
        }
        if let Some((plugin, widget)) = picked.strip_prefix("add:").and_then(ids) {
            if !self.layout.is_full() && self.kind(plugin, widget).is_some() {
                self.edit(true, cx);
                if self.is_editing {
                    self.add(plugin, widget, None, cx);
                    window.focus(&self.focus, cx);
                }
            }
            return;
        }
        match picked.as_ref() {
            "edit" => {
                self.edit(true, cx);
                window.focus(&self.focus, cx);
                return;
            }
            "done" => return self.edit(false, cx),
            _ => {}
        }
        let Some(id) = self.menu_for.take() else {
            return;
        };
        if let Some(size) = picked.strip_prefix("size:").and_then(WidgetSize::named) {
            return self.resize(&id, size, cx);
        }
        match picked.as_ref() {
            "earlier" => self.nudge(&id, false, cx),
            "later" => self.nudge(&id, true, cx),
            "page-back" => self.send(&id, false, cx),
            "page-on" => self.send(&id, true, cx),
            "settings" => self.tell(BoardDeed::Settings { id: id.into() }, cx),
            "remove" => self.remove(&id, cx),
            _ => {}
        }
    }
}
