use std::path::PathBuf;

use fuyu_api::{Point, UserAct};
use fuyu_view::{Action, Node};
use serde_json::Value;

use super::{
    bridge::{At, Bridge},
    home::HOME,
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Takes {
    list: Option<(String, Action)>,
    pictures: bool,
}

impl Takes {
    pub fn of(tree: &Node) -> Self {
        let mut takes = Self::default();
        takes.look(tree);
        takes
    }

    fn look(&mut self, node: &Node) {
        match node {
            Node::Stack(stack) => stack.children.iter().for_each(|child| self.look(child)),
            Node::Preview(preview) => self.look(&preview.content),
            Node::List(list) if list.takes && self.list.is_none() => self.list = Some((list.id.clone(), list.on_files.clone())),
            Node::Textarea(area) => self.pictures |= !area.disabled && !area.on_pictures.is_empty(),
            _ => {}
        }
    }

    fn any(&self) -> bool {
        self.pictures || self.list.is_some()
    }
}

impl Bridge {
    pub(super) fn takes_now(&self, at: &At, takes: Takes) {
        if !matches!(at.surface.point, Point::IslandPage | Point::Widget) {
            return;
        }
        self.takes.borrow_mut().insert(at.clone(), takes);
        let waiting = self.dropped.borrow_mut().remove(at);
        if let Some(paths) = waiting {
            self.give_files(at, paths);
        }
    }

    pub(super) fn takes_gone(&self, plugin: &str) {
        self.takes.borrow_mut().retain(|at, _| &*at.plugin != plugin);
        self.dropped.borrow_mut().retain(|at, _| &*at.plugin != plugin);
    }

    pub(super) fn page_takes(&self, page: &str) -> bool {
        let takes = self.takes.borrow();
        let any = |at: &At| takes.get(at).is_some_and(Takes::any);
        if page == HOME { self.widgets_shown().iter().any(any) } else { At::of(Point::IslandPage, page).as_ref().is_some_and(any) }
    }

    pub(super) fn files_for(&self, page: &str, paths: Vec<PathBuf>) {
        let at = if page == HOME {
            let has_list = |at: &At| self.takes.borrow().get(at).is_some_and(|takes| takes.list.is_some());
            self.widgets_shown().into_iter().find(has_list)
        } else {
            At::of(Point::IslandPage, page)
        };
        let Some(at) = at else { return };
        if self.takes.borrow().contains_key(&at) {
            self.give_files(&at, paths);
        } else {
            self.dropped.borrow_mut().insert(at, paths);
        }
    }

    fn give_files(&self, at: &At, paths: Vec<PathBuf>) {
        let list = self.takes.borrow().get(at).and_then(|takes| takes.list.clone());
        let (Some(kernel), Some((list, action))) = (self.kernel(), list) else {
            log::info!("plugins: {} has no list on {} for the files that were dropped", at.plugin, at.surface.id);
            return;
        };
        let paths = paths.iter().map(|path| Value::String(path.to_string_lossy().into_owned())).collect();
        kernel.act(&at.plugin, at.surface.clone(), UserAct { action, list: Some(list), value: Some(Value::Array(paths)), ..UserAct::default() });
    }
}
