mod beside;
mod forward;

use app_kit::{
    Lang, Size, Theme,
    badge::Keys,
    context_menu::{MenuGroup, MenuItem, MenuSpec},
    input::{EditorFocus, editor_focus},
};
use app_shell_core::board::{
    size::WidgetSize,
    target::{nudged, to_page},
};
use gpui::{
    App, Bounds, Context, FocusHandle, Focusable, Pixels, SharedString, TruncateFrom, Window, font,
};

use super::{
    Board, HomeSettingsVisit, Mode,
    menu_source::Source,
    visibility::Target,
    words::{Word, removal_position, size},
};

const SEARCH_FROM: usize = 9;

pub(super) struct Owner {
    target: Target,
    source: Option<Source>,
    pub(super) rem: Pixels,
    actions: Vec<MenuGroup>,
    before: Option<FocusHandle>,
    may_refocus: bool,
}

impl Owner {
    fn source_current(&self, board: &Board) -> bool {
        self.source
            .as_ref()
            .is_some_and(|source| source.current(board, &self.target))
    }

    fn visible(&self, board: &mut Board, window: &Window, cx: &App) -> bool {
        self.rem == window.rem_size()
            && self.target.current(board)
            && board.card_visible(self.target.index(), window, cx)
    }
}

fn item(id: &'static str, icon: &'static str, word: Word, lang: Lang) -> MenuItem {
    MenuItem::new(id, word.shared(lang)).icon(icon)
}

fn ids(key: &str) -> Option<(&str, &str)> {
    let (length, pair) = key.split_once(':')?;
    pair.split_at_checked(length.parse().ok()?)
}

impl Board {
    pub(super) fn prepare_adding(&mut self) {
        let kinds = self.kinds.iter();
        let group = MenuGroup::new(
            kinds
                .map(|kind| {
                    let id = format!("add:{}:{}{}", kind.plugin.len(), kind.plugin, kind.widget);
                    MenuItem::new(id, kind.title.clone())
                        .icon(kind.icon.clone())
                        .hint(kind.maker.clone())
                        .disabled(self.layout.is_full())
                })
                .collect(),
        );
        self.menu_sources.offer(group);
    }

    fn removal_detail(
        &self,
        target: &Target,
        name: &str,
        window: &Window,
        cx: &App,
    ) -> SharedString {
        let theme = Theme::of(cx);
        let rem = window.rem_size();
        let letter = theme.text_size(Size::S).to_pixels(rem);
        let controls = theme.control_height(Size::Xs).to_pixels(rem) * 2.0
            + theme.space(Size::M).to_pixels(rem) * 2.0;
        let room = (target.place(self).size.width - controls).clamp(letter, letter * 8.0);
        let mut line = cx.text_system().line_wrapper(font(theme.font.clone()), letter);
        let name = name.trim();
        let cut = line.truncation_range(name, room, "…", TruncateFrom::End);
        let prefix = cut.as_ref().map_or(name, |range| &name[..range.start]);
        let index = target.index();
        let repeated = self.layout.items.iter().enumerate().any(|(at, item)| {
            if at == index {
                return false;
            }
            let other = self
                .kind(&item.plugin, &item.widget)
                .map_or(Word::GoneShort.text(theme.lang), |kind| kind.title.trim());
            other == name || cut.is_some() && other.starts_with(prefix)
        });
        let detail = if repeated || prefix.is_empty() || prefix.contains(['\r', '\n']) {
            let plan = self.plan();
            let cell = plan.cells[index];
            let column = cell.column % plan.grid.columns.max(1);
            let page = (plan.pages() > 1).then(|| plan.page_of(index) + 1);
            removal_position(page, cell.row + 1, column + 1, theme.lang)
        } else if cut.is_some() {
            format!("{prefix}…")
        } else {
            name.to_owned()
        };
        let number = index + 1;
        match theme.lang {
            Lang::Zh => format!("第 {number} 个 · {detail}").into(),
            Lang::En => format!("#{number} · {detail}").into(),
        }
    }

    fn for_widget(
        &self,
        target: &Target,
        name: &str,
        window: &Window,
        cx: &App,
    ) -> Vec<MenuGroup> {
        let index = target.index();
        let lang = Theme::of(cx).lang;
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
                    .limit_shortcut_to_page()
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
                    .hint(self.removal_detail(target, name, window, cx))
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
        if let Some(adding) = &self.menu_sources.adding {
            whole.push(item("add", "plus", Word::Add, lang).inside(vec![adding.group.clone()]));
        }
        whole.push(if self.is_editing {
            item("done", "check", Word::Done, lang)
        } else {
            item("edit", "layout-grid", Word::Edit, lang)
        });
        groups.push(MenuGroup::new(whole));
        MenuSpec::new(name, groups)
    }

    fn disable_card_actions(&mut self, cx: &mut Context<Self>) {
        let menu = self.menu().filter(|menu| menu.read(cx).is_open()).cloned();
        let Some(owner) = &mut self.menu_for else { return };
        owner.source = None;
        if owner.actions.is_empty() {
            return;
        }
        let Some(menu) = menu else {
            owner.actions.clear();
            return;
        };
        for item in owner.actions.iter_mut().flat_map(|group| &mut group.items) {
            item.disabled = true;
        }
        let actions = owner.actions.clone();
        let lang = Theme::of(cx).lang;
        let spec = self.menu_spec(self.title().shared(lang), actions, lang);
        menu.update(cx, |menu, cx| menu.respec(spec, cx));
        cx.notify();
    }

    pub(super) fn check_menu_source(&mut self, cx: &mut Context<Self>) {
        if let Some(owner) = &self.menu_for
            && !owner.actions.is_empty()
            && (!owner.target.current(self) || !owner.source_current(self))
        {
            self.disable_card_actions(cx);
        }
    }

    pub(super) fn check_menu(&mut self, cx: &mut Context<Self>) {
        if self.menu().is_some_and(|menu| menu.read(cx).is_open())
            && self.menu_for.as_ref().is_none_or(|owner| !owner.target.current(self))
        {
            self.at = None;
            if self.menu_for.as_ref().is_some_and(|owner| owner.source.is_some()) {
                self.disable_card_actions(cx);
            }
        }
    }

    pub(super) fn check_painted_menu(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(menu) = self.menu().filter(|menu| menu.read(cx).is_open()).cloned() else {
            return;
        };
        if self.menu_for.as_ref().is_none_or(|owner| {
            owner.source.is_none() || owner.actions.is_empty()
        }) {
            return;
        }
        let board = cx.weak_entity();
        window.defer(cx, move |window, cx| {
            drop(board.update(cx, |board, cx| {
                if board.menu() != Some(&menu) || !menu.read(cx).is_open() {
                    return;
                }
                let Some(owner) = board.menu_for.take() else { return };
                let visible = menu.focus_handle(cx).is_focused(window)
                    && owner.visible(board, window, cx);
                board.menu_for = Some(owner);
                if !visible {
                    board.disable_card_actions(cx);
                }
            }));
        });
    }

    pub(super) fn open_menu(
        &mut self,
        target: Option<Target>,
        place: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if target.as_ref().is_some_and(|target| !target.current(self)) {
            return;
        }
        let Some(menu) = self.start_menu(false, window, cx) else {
            return;
        };
        let before = window.focused(cx);
        let may_refocus = matches!(editor_focus(window, cx), EditorFocus::Floor | EditorFocus::Control);
        if self.at.as_deref() != target.as_ref().map(Target::id) {
            self.at = None;
        }
        let theme = Theme::of(cx);
        let lang = theme.lang;
        let mut valid = true;
        let mut anchor = place;
        let spec = if let Some(target) = target {
            let name = self
                .kind_of(target.id())
                .map_or_else(|| Word::GoneShort.shared(lang), |kind| kind.title.clone());
            let actions = self.for_widget(&target, &name, window, cx);
            let owner = Owner {
                source: self.painted_source(&target),
                target,
                rem: window.rem_size(),
                actions: actions.clone(),
                before,
                may_refocus,
            };
            valid = owner.visible(self, window, cx) && owner.source_current(self);
            let spec = self.menu_spec(name, actions, lang);
            anchor = self.beside(&owner.target, place, &spec, &theme, window);
            self.menu_for = Some(owner);
            spec
        } else {
            self.menu_spec(self.title().shared(lang), Vec::new(), lang)
        };
        menu.update(cx, |menu, cx| menu.open(spec, anchor, window, cx));
        if !valid {
            self.disable_card_actions(cx);
        }
    }

    pub(super) fn open_adding(
        &mut self,
        place: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let toggle = self.adding_menu;
        let Some(menu) = self.start_menu(toggle, window, cx) else {
            return;
        };
        let Some(adding) = &self.menu_sources.adding else { return };
        let mut spec = MenuSpec::new(Word::Add.shared(Theme::of(cx).lang), vec![adding.group.clone()]);
        spec.search = adding.group.items.len() >= SEARCH_FROM;
        self.adding_menu = true;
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
        self.adding_menu = false;
        let adding = self.menu_sources.adding.take();
        if !self.is_shown || !self.focus.is_rendered(window) {
            return;
        }
        if let Some((plugin, widget)) = picked.strip_prefix("add:").and_then(ids) {
            if !self.layout.is_full()
                && let Some(source) = adding.as_ref().and_then(|adding| adding.offered(picked))
                && source.current_for(self, plugin, widget)
            {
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
        let Some(owner) = owner else { return };
        if !owner.visible(self, window, cx)
            || !owner.actions.iter().flat_map(|group| &group.items)
                .any(|item| item.id == *picked && !item.disabled)
            || !owner.source_current(self)
        {
            self.at = None;
            cx.notify();
            return;
        }
        let return_focus = owner.may_refocus
            && window.focused(cx) == owner.before
            && matches!(editor_focus(window, cx), EditorFocus::Floor | EditorFocus::Control);
        let id = owner.target.id().to_owned();
        if let Some(size) = picked.strip_prefix("size:").and_then(WidgetSize::named) {
            if self.sizes_of(&id).contains(&size) {
                self.resize(&id, size, cx);
                if self.is_editing && return_focus {
                    window.focus(&self.focus, cx);
                }
            }
            return;
        }
        match picked.as_ref() {
            "settings" => {
                if let Some(kind) = self.kind_of(&id).filter(|kind| kind.settings)
                    && let Some(source) = owner.source
                {
                    forward::settings(id, kind, source, window, cx);
                }
            }
            _ if !self.is_editing => {}
            "earlier" => {
                self.nudge(&id, false, cx);
                if return_focus {
                    window.focus(&self.focus, cx);
                }
            }
            "later" => {
                self.nudge(&id, true, cx);
                if return_focus {
                    window.focus(&self.focus, cx);
                }
            }
            "page-back" => {
                self.send(&id, false, cx);
                if return_focus {
                    window.focus(&self.focus, cx);
                }
            }
            "page-on" => {
                self.send(&id, true, cx);
                if return_focus {
                    window.focus(&self.focus, cx);
                }
            }
            "remove" => {
                self.at = None;
                self.remove(&id, cx);
                if return_focus {
                    window.focus(&self.focus, cx);
                }
                self.await_paint(window, cx);
            }
            _ => {}
        }
    }
}
