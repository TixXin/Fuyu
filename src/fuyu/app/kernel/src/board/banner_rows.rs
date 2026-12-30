use std::sync::Arc;

use fuyu_api::{Point, Surface};

use crate::{Kernel, PluginState, lock};

impl Kernel {
    pub fn banner_rows_match(&self, plugin: &str, surface: &Surface, revision: u64, owner: &PluginState) -> bool {
        if surface.point != Point::Banner {
            return false;
        }
        let key = (Arc::from(plugin), surface.clone());
        let table = lock(&self.0.board.0);
        table.all.get(&key).is_some_and(|item| {
            item.available(revision) && item.answer_owner.upgrade().is_some_and(|original| {
                original.id.as_ref() == plugin && owner.matches_manifest(&original.manifest) == Some(true)
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use fuyu_api::{Inbound, Outbound, raw, view::{Banner, Level, list}};

    use super::*;
    use crate::{PluginRecord, fake::{self, World}};

    #[tokio::test(start_paused = true)]
    async fn a_live_publisher_does_not_authorize_a_same_version_replacement() {
        const ID: &str = "@sample/review";
        const POINTS: &str = r#"points = [
            { kind = "island.banner/v2", id = "ask", title = { zh = "审批", en = "Review" } }
        ]"#;
        let world = World::new();
        world.fakes.script("original", || fake::plain(&[], |message, out| {
            if matches!(message, Inbound::Start(_)) {
                let card = Banner::new().with_level(Level::Urgent)
                    .with_content(Some(Box::new(list("items", 120).into())));
                out.said.push(Outbound::Put {
                    surface: Surface::new(Point::Banner, "ask"), content: raw(&card).unwrap(),
                });
            }
            Ok(())
        }));
        world.install(ID, "original", POINTS).await;
        world.up(ID).await;
        let kernel = &world.kernel;
        let publisher = lock(&kernel.0.book).packages[ID].clone();
        let state = || match kernel.plugin_states().remove(ID).unwrap() {
            PluginRecord::Installed(state) => state,
            PluginRecord::Unknown => panic!(),
        };
        let surface = Surface::new(Point::Banner, "ask");
        let revision = kernel.banner_revision(ID, "ask").unwrap();
        let old = state();
        assert!(kernel.banner_rows_match(ID, &surface, revision, &old));
        assert!(!kernel.banner_rows_match(ID, &surface, revision + 1, &old));
        assert!(!kernel.banner_rows_match(ID, &Surface::new(Point::Banner, "other"), revision, &old));
        world.fakes.script("replacement", fake::quiet);
        world.install(ID, "replacement", POINTS).await;
        world.up(ID).await;
        assert_eq!(kernel.banner_revision(ID, "ask"), Some(revision));
        let new = state();
        assert_eq!(new.version, old.version);
        assert_eq!(new.runtime, old.runtime);
        assert!(!kernel.banner_rows_match(ID, &surface, revision, &new));
        drop(publisher);
        kernel.close().await;
    }
}
