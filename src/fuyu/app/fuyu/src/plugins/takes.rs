use std::path::PathBuf;

use app_system_base::path::to_slash;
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

    pub(super) fn card_takes(&self, face: &str) -> bool {
        self.face_at(face).is_some_and(|at| self.takes.borrow().get(&at).is_some_and(|takes| takes.list.is_some()))
    }

    pub(super) fn card_dropped(&self, face: &str, paths: Vec<PathBuf>) {
        if let Some(at) = self.face_at(face) {
            self.give_files(&at, paths);
        }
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
        let paths = paths.iter().map(|path| Value::String(to_slash(path))).collect();
        kernel.act(&at.plugin, at.surface.clone(), UserAct::new(action).with_list(Some(list)).with_value(Some(Value::Array(paths))));
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use app_kit::{Spec, Theme, install};
    use app_shell_ui::{Host, Island, Room};
    use fuyu_api::{Inbound, Surface};
    use fuyu_view::{Node, list};
    use gpui::{SharedString, TestAppContext};
    use serde_json::json;

    use super::*;
    use crate::offer::fake;

    #[gpui::test]
    fn hidden_pages_discard_unfinished_drops_and_delivered_paths_use_slashes(cx: &mut TestAppContext) {
        const PLUGIN: &str = "@a/files";
        const PAGE: &str = "@a/files#main";
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let world = runtime.block_on(async {
            let world = fake::World::new();
            world.fakes.script("files", || fake::plain(&[], |message, out| {
                if let Inbound::Command { id, .. } = message {
                    out.done(*id, serde_json::Value::Null);
                }
                Ok(())
            }));
            world.install(PLUGIN, "files", r#"
                points = [{ kind = "island.page/v2", id = "main", title = { zh = "页", en = "Page" }, takes_files = true }]
                commands = [{ id = "ping", title = { zh = "等", en = "Ping" } }]
            "#).await;
            world.up(PLUGIN).await;
            world
        });
        let (bridge, _) = Bridge::new(false);
        bridge.kernel.replace(Some(world.kernel.clone()));
        cx.update(|cx| install(Theme::new(&Spec::default()), cx));
        let host = bridge.clone();
        let _island = cx.add_window(move |_, _| {
            Island::new(host, Default::default(), Default::default(), Room { width: 1000.0, height: 700.0 })
        });
        let page = SharedString::from(PAGE);
        let at = At::of(Point::IslandPage, PAGE).unwrap();
        let stale = PathBuf::from(if cfg!(windows) { r"C:\旧\甲.txt" } else { "/旧/甲.txt" });
        let fresh = PathBuf::from(if cfg!(windows) { r"\\?\C:\新\乙.txt" } else { "/新/乙.txt" });
        cx.update(|cx| {
            bridge.seen(PAGE, true, cx);
            bridge.files_dropped(&page, vec![stale.clone()], cx);
            assert!(bridge.dropped.borrow().contains_key(&at));
            bridge.page_seen(page.clone(), false);
            assert!(!bridge.dropped.borrow().contains_key(&at));
            bridge.files_dropped(&page, vec![stale], cx);
            assert!(bridge.dropped.borrow().contains_key(&at));
            bridge.seen(PAGE, false, cx);
            assert!(!bridge.dropped.borrow().contains_key(&at));
            bridge.seen(PAGE, true, cx);
            let mut items = list("items", 0);
            items.takes = true;
            items.on_files = Action::of(&"import");
            let tree = Node::from(items);
            bridge.takes_now(&at, Takes::of(&tree));
            bridge.files_dropped(&page, vec![fresh.clone()], cx);
        });
        runtime.block_on(world.kernel.command(PLUGIN, "ping", None)).unwrap();
        let acts: Vec<_> = fake::lock(&world.fakes.heard).iter().filter_map(|(_, text)| {
            match serde_json::from_str::<Inbound>(text).ok()? {
                Inbound::Act { surface, act, .. } => Some((surface, act.list, act.value)),
                _ => None,
            }
        }).collect();
        let expected = if cfg!(windows) { "C:/新/乙.txt" } else { "/新/乙.txt" };
        assert_eq!(acts, [(Surface::page("main"), Some("items".into()), Some(json!([expected])))]);
        runtime.block_on(world.kernel.close());
    }
}
