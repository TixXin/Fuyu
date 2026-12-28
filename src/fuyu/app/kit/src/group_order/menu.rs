use gpui::{Bounds, Context, Pixels, SharedString, Window, point, size, px};

use crate::{Lang, Word, context_menu::{MenuGroup, MenuItem, MenuSpec}, list::rows::home};

use super::{Cursor, GroupOrder, Piece};

impl GroupOrder {
    pub(super) fn open_menu(&mut self, id: SharedString, lang: Lang, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let is_loose = !self.spec.disabled && self.spec.loose.contains(&id);
        if !self.spec.editable(&id) && !is_loose || self.drag.is_some() {
            return false;
        }
        let Some(at) = self.spec.rows.place(&id) else { return false };
        let Some(row) = self.spec.rows.find(at) else { return false };
        let in_trays = !self.spec.trays.is_empty();
        let place = if in_trays { self.places.at(&Piece::Pill(id.clone())) } else { self.layout.rows.get(at).map(|cell| cell.get()) };
        let Some(place) = place else { return false };
        let from = home(&self.spec.groups, self.spec.total, at);
        let mut groups = Vec::new();
        let quick = from.and_then(|from| self.spec.trays.get(from)?.quick.as_ref()).filter(|_| !self.spec.editable(&id));
        if let Some(quick) = quick {
            let spec = MenuSpec::new(self.spec.label(row), vec![MenuGroup::new(vec![MenuItem::new(format!("extra:{}", quick.id), quick.label.clone())])]);
            return self.show_menu(id, spec, in_trays, place, window, cx);
        }
        let ways = if in_trays {
            [("left", Word::MoveLeft, "arrow-left", "Alt+Left"), ("right", Word::MoveRight, "arrow-right", "Alt+Right")]
        } else {
            [("up", Word::MoveUp, "arrow-up", "Alt+Up"), ("down", Word::MoveDown, "arrow-down", "Alt+Down")]
        };
        let steps = ways.into_iter()
            .filter(|(key, ..)| self.next_gap(&id, key).is_some_and(|gap| !in_trays || gap.group == from))
            .map(|(key, word, icon, keys)| MenuItem::new(key, word.text(lang)).icon(icon).shortcut(keys)).collect::<Vec<_>>();
        if !steps.is_empty() {
            groups.push(MenuGroup::new(steps));
        }
        let moves: Vec<_> = self.spec.groups.iter().enumerate().filter(|(g, _)| Some(*g) != from).map(|(at, group)| {
            if let Some(tray) = self.spec.trays.get(at) {
                let item = MenuItem::new(format!("to:{}", group.id), tray.send.label.clone());
                return tray.send.icon.clone().map_or_else(|| item.clone(), |icon| MenuItem { icon: Some(icon), ..item.clone() });
            }
            let title = match lang {
                Lang::Zh => format!("移到{}", group.title),
                Lang::En => format!("Move to {}", group.title),
            };
            MenuItem::new(format!("to:{}", group.id), title).icon("corner-down-right")
        }).collect();
        if !moves.is_empty() {
            groups.push(MenuGroup::new(moves));
        }
        if self.spec.on_action.is_some() && !self.spec.actions.is_empty() {
            groups.push(MenuGroup::new(self.spec.actions.iter().map(|action| MenuItem {
                icon: action.icon.clone(),
                hint: action.hint.clone(),
                ..MenuItem::new(format!("extra:{}", action.id), action.label.clone())
            }).collect()));
        }
        let spec = MenuSpec::new(self.spec.label(row), groups);
        self.show_menu(id, spec, in_trays, place, window, cx)
    }

    fn show_menu(&mut self, id: SharedString, spec: MenuSpec, in_trays: bool, place: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.about = Some(id.clone());
        self.cursor = Some(Cursor::Row(id));
        window.focus(&self.handle, cx);
        let anchor = if in_trays { place } else { Bounds::new(point(place.right() - px(30.0), place.top()), size(px(30.0), place.size.height)) };
        self.menu.update(cx, |menu, cx| menu.open(spec, anchor, window, cx));
        cx.notify();
        true
    }

    pub(super) fn picked(&mut self, key: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.about.take().filter(|id| self.spec.editable(id)) else { return };
        if let Some(action) = key.strip_prefix("extra:") {
            if let Some(item) = self.spec.actions.iter().find(|item| item.id == action)
                && let Some(choose) = self.spec.on_action.clone()
            {
                let action = item.id.clone();
                window.defer(cx, move |window, cx| choose((id, action), window, cx));
            }
            return;
        }
        let gap = if let Some(target) = key.strip_prefix("to:") {
            self.spec.groups.iter().position(|group| group.id == target).map(|g| self.spec.end(g))
        } else {
            self.next_gap(&id, key)
        };
        if let Some(gap) = gap {
            self.confirm(&id, gap, cx);
        }
    }
}
