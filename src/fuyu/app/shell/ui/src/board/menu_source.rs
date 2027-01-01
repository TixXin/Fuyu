use std::{collections::BTreeSet, rc::Rc};

use app_kit::context_menu::MenuGroup;
use gpui::{Context, SharedString};

use super::{Board, WidgetKind, WidgetSource, visibility::Target};

type Check = Rc<dyn Fn(&str, &str, bool) -> WidgetSource>;

#[derive(Default)]
pub(super) struct Sources {
    current: Option<Check>,
    painted: Option<Check>,
    changed: BTreeSet<String>,
    pub(super) adding: Option<Adding>,
}

pub(super) struct Adding {
    pub(super) group: MenuGroup,
    source: Source,
}

impl Adding {
    pub(super) fn offered(&self, picked: &SharedString) -> Option<&Source> {
        self.group.items.iter()
            .any(|item| item.id == *picked && !item.disabled)
            .then_some(&self.source)
    }
}

impl Sources {
    pub(super) fn offer(&mut self, group: MenuGroup) {
        self.adding = (!group.items.is_empty()).then(|| Adding {
            group,
            source: Source { check: self.current.clone(), missing: false },
        });
    }

    pub(super) fn paint(&mut self) {
        self.painted.clone_from(&self.current);
        self.changed.clear();
    }
}

pub(super) struct Source {
    check: Option<Check>,
    missing: bool,
}

impl Source {
    pub(super) fn has_check(&self) -> bool {
        self.check.is_some()
    }

    pub(super) fn current(&self, board: &Board, target: &Target) -> bool {
        let Some(item) = board.layout.items.get(target.index()) else {
            return false;
        };
        self.current_for(board, &item.plugin, &item.widget)
    }

    pub(super) fn current_for(&self, board: &Board, plugin: &str, widget: &str) -> bool {
        if !board.is_ready
            || self.check.is_some() != board.menu_sources.current.is_some()
            || self.missing != board.kind(plugin, widget).is_none()
        {
            return false;
        }
        let Some(check) = &self.check else { return true };
        match check(plugin, widget, self.missing) {
            WidgetSource::SamePackage => !self.missing,
            WidgetSource::Missing => self.missing,
            WidgetSource::Unknown => false,
        }
    }
}

impl Board {
    pub(super) fn receive_kinds(
        &mut self,
        kinds: Vec<WidgetKind>,
        check: Option<Check>,
        cx: &mut Context<Self>,
    ) {
        let changed_host = self.menu_sources.current.is_some() != check.is_some();
        for item in &self.layout.items {
            if self.menu_target(&item.id).is_none() {
                continue;
            }
            let known = self.kind(&item.plugin, &item.widget).is_some();
            let next = kinds
                .iter()
                .any(|kind| kind.plugin == item.plugin && kind.widget == item.widget);
            if !self.is_ready || changed_host || known != next {
                self.menu_sources.changed.insert(item.id.clone());
            }
        }
        self.menu_sources.current = check;
        self.is_ready = true;
        self.kinds = kinds;
        self.check_menu_source(cx);
        self.settle(cx);
    }

    pub(super) fn painted_source(&self, target: &Target) -> Option<Source> {
        if self.menu_sources.changed.contains(target.id()) {
            return None;
        }
        Some(Source {
            check: self.menu_sources.painted.clone(),
            missing: self.kind_of(target.id()).is_none(),
        })
    }
}
