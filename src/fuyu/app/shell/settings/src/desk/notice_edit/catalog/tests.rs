use std::sync::Arc;

use fuyu_api::{Manifest, PluginRuntime::{self, Node, Rust}, Point, PointEntry, Words};
use serde_json::json;

use super::{Blocked, Catalog, Disabled, Missing, Paused, Ready, Unknown};
use crate::{
    NoticeEdit, NoticeSaveError::{Conflict, Unavailable}, NoticeSnapshot, NoticeSourceEdit,
    NoticeSwitchEdit,
};

const NORTH: &str = "@north/same";
const SOUTH: &str = "@south/same";

fn package(plugin: &str, runtime: PluginRuntime, kind: Point) -> Arc<Manifest> {
    let title = Words::new("示例".into(), "Example".into());
    let mut manifest = Manifest::new(
        plugin.into(), "1.0".into(), "MIT".into(), title.clone(), Words::default(), "box".into(),
    );
    manifest.runtime = runtime;
    manifest.points.push(PointEntry::new(kind, "chat".into(), title));
    Arc::new(manifest)
}

fn snapshot(manifests: &[&Arc<Manifest>]) -> NoticeSnapshot {
    let mut catalog = Catalog::default();
    for manifest in manifests {
        catalog.add(manifest, 42);
    }
    let fields = super::super::Fields::read(&serde_json::Map::new());
    NoticeSnapshot { fields, catalog: Some(catalog) }
}

fn edit(plugin: &str) -> NoticeEdit {
    let choice = NoticeSourceEdit { enabled: Some(Some(true)), ..Default::default() };
    NoticeEdit {
        sources: [((plugin.into(), "chat".into()), choice)].into(),
        ..Default::default()
    }
}

#[test]
fn the_same_title_version_time_and_banner_are_not_the_same_installation() {
    for runtime in [Rust, Node] {
        let north = package(NORTH, runtime, Point::Banner);
        let south = package(SOUTH, runtime, Point::Banner);
        let before = snapshot(&[&north, &south]);
        assert_eq!(before.source_state(NORTH, "chat"), Ready(runtime));
        let offers = before.sources().unwrap();
        assert_eq!(offers[0].title, offers[1].title);
        assert_ne!(offers[0].key, offers[1].key);
        let reordered = snapshot(&[&south, &north]);
        assert_eq!(before.check_sources(&reordered, &edit(NORTH)), Ok(()));
        drop(north);
        let replacement = package(NORTH, runtime, Point::Banner);
        let after = snapshot(&[&south, &replacement]);
        assert_eq!(before.check_sources(&after, &edit(NORTH)), Err(Conflict));
        assert_eq!(before.check_sources(&after, &edit(SOUTH)), Ok(()));
        let switch = NoticeSwitchEdit { busy: Some(false), ..Default::default() };
        for change in [
            NoticeEdit { switches: [(NORTH.into(), switch)].into(), ..Default::default() },
            NoticeEdit { order: Some(vec![SOUTH.into(), NORTH.into()]), ..Default::default() },
        ] {
            assert_eq!(before.check_sources(&after, &change), Err(Conflict));
        }
    }
}

#[test]
fn missing_paused_disabled_unknown_and_wrong_declarations_do_not_accept_a_draft() {
    let rust = package(NORTH, Rust, Point::Banner);
    let before = snapshot(&[&rust]);
    let change = edit(NORTH);
    let empty = snapshot(&[]);
    assert!(empty.sources().unwrap().is_empty());
    assert_eq!(empty.source_state(NORTH, "chat"), Missing);
    assert_eq!(before.check_sources(&empty, &change), Err(Conflict));
    let widget = snapshot(&[&package(NORTH, Rust, Point::Widget)]);
    assert_eq!(widget.source_state(NORTH, "chat"), Missing);
    assert_eq!(before.check_sources(&widget, &change), Err(Conflict));
    let node = snapshot(&[&package(NORTH, Node, Point::Banner)]);
    assert_eq!(before.check_sources(&node, &change), Err(Conflict));
    for (state, error) in [
        (Paused, Unavailable), (Unknown, Unavailable), (Disabled, Conflict), (Blocked, Unavailable),
    ] {
        let mut next = empty.clone();
        next.catalog.as_mut().unwrap().packages.insert(NORTH.into(), Err(state));
        assert_eq!(next.source_state(NORTH, "chat"), state);
        assert_eq!(before.check_sources(&next, &change), Err(error));
        assert_eq!(next.check_sources(&before, &change), Err(Unavailable));
    }
}

#[test]
fn a_replacement_cannot_be_accepted_as_confirmation_even_if_it_already_has_the_target() {
    let first = package(NORTH, Rust, Point::Banner);
    let next = package(NORTH, Rust, Point::Banner);
    let original = snapshot(&[&first]);
    let mut latest = snapshot(&[&next]);
    let parts = json!({"notices":{"wishes":{"sources_on":[[NORTH,"chat"]]}}});
    latest.fields = super::super::Fields::read(parts.as_object().unwrap());
    assert_eq!(original.check_applied(&latest, &edit(NORTH)), Err(Conflict));
    latest.catalog = original.catalog.clone();
    assert_eq!(original.check_applied(&latest, &edit(NORTH)), Ok(()));
}
