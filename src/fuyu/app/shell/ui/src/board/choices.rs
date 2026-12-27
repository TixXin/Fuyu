use app_kit::{
    Lang, Size, Theme,
    badge::Keys,
    context_menu::{MenuGroup, MenuItem, MenuSpec},
};
use app_shell_core::board::{
    size::WidgetSize,
    target::{nudged, to_page},
};
use gpui::{App, Bounds, Context, Pixels, SharedString, Window};

use super::{
    Board, BoardDeed, Mode,
    words::{Word, size},
};
use crate::island::now;

const SEARCH_FROM: usize = 9;

pub(super) struct Owner {
    id: String,
    plugin: String,
    widget: String,
    index: usize,
    turn: usize,
    pub(super) rem: Pixels,
    actions: Vec<MenuGroup>,
}

impl Owner {
    fn visible(&self, board: &Board, cx: &App) -> bool {
        let Some(index) = board.layout.index(&self.id) else {
            return false;
        };
        let item = &board.layout.items[index];
        if item.plugin != self.plugin
            || item.widget != self.widget
            || index != self.index
            || board.turned != self.turn
            || board.hand.carried().is_some()
        {
            return false;
        }
        let plan = board.plan();
        let view = board.view_height();
        if plan.page_of(index) != board.page || board.room.width <= 0.0 || view <= 0.0 {
            return false;
        }
        if board.deepest() == 0.0 {
            return true;
        }
        let frame = plan.frame(index);
        let top = frame.top * plan.grid.scale;
        let height = frame.height * plan.grid.scale;
        let theme = Theme::of(cx);
        let pixels = |rem: gpui::Rems| f64::from(f32::from(rem.to_pixels(self.rem)));
        let inset = pixels(theme.space(Size::Xs));
        let title = inset + pixels(theme.control_height(Size::Xs));
        let needed = title.max((height * 2.0 / 3.0).min(view));
        let clear = |y: f64| y + inset >= board.down && y + needed <= board.down + view + 0.5;
        let drawn = board.spots.get(&self.id).map_or(top, |spot| {
            spot.top + board.glides.offset(&self.id, board.length(cx), now(cx)).1
        });
        clear(top) && clear(drawn)
    }
}

fn item(id: &'static str, icon: &'static str, word: Word, lang: Lang) -> MenuItem {
    MenuItem::new(id, word.shared(lang)).icon(icon)
}

fn removal_hint(name: &str, number: usize, lang: Lang) -> SharedString {
    let mut short: String = name.chars().take(16).collect();
    if short.len() < name.len() {
        short.push('…');
    }
    match lang {
        Lang::Zh => format!("第 {number} 个 · {short}").into(),
        Lang::En => format!("#{number} · {short}").into(),
    }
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

    fn for_widget(&self, index: usize, name: &str, lang: Lang) -> Vec<MenuGroup> {
        let shown = &self.layout.items[index];
        let id = shown.id.as_str();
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
                    .hint(removal_hint(name, index + 1, lang))
                    .shortcut(Keys::in_window("Delete").shown())
                    .danger(),
            );
        }
        if !last.is_empty() {
            groups.push(MenuGroup::new(last));
        }
        groups
    }

    fn menu_spec(&self, name: SharedString, mut groups: Vec<MenuGroup>, lang: Lang) -> MenuSpec {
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
        MenuSpec::new(name, groups)
    }

    pub(super) fn check_menu(&mut self, cx: &mut Context<Self>) {
        let Some(mut owner) = self.menu_for.take() else {
            return;
        };
        if !owner.actions.is_empty() && !owner.visible(self, cx) {
            let mut actions = std::mem::take(&mut owner.actions);
            if let Some(menu) = self.menu().filter(|menu| menu.read(cx).is_open()) {
                for item in actions.iter_mut().flat_map(|group| &mut group.items) {
                    item.disabled = true;
                }
                let lang = Theme::of(cx).lang;
                let spec = self.menu_spec(Word::Board.shared(lang), actions, lang);
                menu.update(cx, |menu, cx| menu.respec(spec, cx));
            }
        }
        self.menu_for = Some(owner);
    }

    pub(super) fn open_menu(
        &mut self,
        id: Option<&str>,
        place: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = self.start_menu(false, window, cx) else {
            return;
        };
        let lang = Theme::of(cx).lang;
        let spec = if let Some(id) = id {
            let Some(index) = self.layout.index(id) else {
                return;
            };
            let shown = &self.layout.items[index];
            let name = self
                .kind_of(id)
                .map_or_else(|| Word::GoneShort.shared(lang), |kind| kind.title.clone());
            let actions = self.for_widget(index, &name, lang);
            self.menu_for = Some(Owner {
                id: id.to_owned(),
                plugin: shown.plugin.clone(),
                widget: shown.widget.clone(),
                index,
                turn: self.turned,
                rem: window.rem_size(),
                actions: actions.clone(),
            });
            self.menu_spec(name, actions, lang)
        } else {
            self.menu_spec(Word::Board.shared(lang), Vec::new(), lang)
        };
        menu.update(cx, |menu, cx| menu.open(spec, place, window, cx));
        self.check_menu(cx);
    }

    pub(super) fn open_adding(
        &mut self,
        place: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = self.start_menu(true, window, cx) else {
            return;
        };
        let mut spec = MenuSpec::new(Word::Add.shared(Theme::of(cx).lang), vec![self.addable()]);
        spec.search = self.kinds.len() >= SEARCH_FROM;
        menu.update(cx, |menu, cx| menu.toggle(spec, place, window, cx));
    }

    pub(super) fn picked(
        &mut self,
        picked: &SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Mode::Island { bound, picked: heard, .. } = &mut self.mode else {
            return;
        };
        if *bound != window.window_handle() || heard.take().is_none() {
            return;
        }
        let owner = self.menu_for.take();
        if !self.is_shown || !self.focus.is_rendered(window) {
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
        let Some(owner) = owner.filter(|owner| !owner.actions.is_empty() && owner.visible(self, cx)) else {
            return;
        };
        let id = owner.id;
        if let Some(size) = picked.strip_prefix("size:").and_then(WidgetSize::named) {
            if self.sizes_of(&id).contains(&size) {
                self.resize(&id, size, cx);
            }
            return;
        }
        match picked.as_ref() {
            "settings" if self.kind_of(&id).is_some_and(|kind| kind.settings) => {
                self.tell(BoardDeed::Settings { id: id.into() }, cx)
            }
            _ if !self.is_editing => {}
            "earlier" => self.nudge(&id, false, cx),
            "later" => self.nudge(&id, true, cx),
            "page-back" => self.send(&id, false, cx),
            "page-on" => self.send(&id, true, cx),
            "remove" => self.remove(&id, cx),
            _ => {}
        }
    }
}
