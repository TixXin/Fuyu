use std::collections::HashSet;

use app_kernel::Plugin;
use fuyu_api::{Point, PointEntry};
use gpui::SharedString;
use serde_json::Value;

use super::{convert, points};
use crate::plugins::pages;

fn pages_of<'a>(plugins: &'a [Plugin], name: &'a str) -> impl Iterator<Item = SharedString> + 'a {
    let owner = name.split_once('#').map(|(id, _)| id);
    plugins
        .iter()
        .filter(move |plugin| match owner {
            Some(id) => plugin.id.as_ref() == id,
            None => plugin.id.as_ref() == name || plugin.id.rsplit('/').next() == Some(name),
        })
        .filter(|plugin| pages::standing(&plugin.status).is_some())
        .flat_map(|plugin| points(plugin, Point::IslandPage).map(|page| convert::key(&plugin.id, &page.id)))
        .filter(move |key| owner.is_none() || key.as_ref() == name)
}

pub(super) fn only_on(point: &PointEntry, plugins: &[Plugin]) -> Option<Vec<SharedString>> {
    let Some(said) = point.extra.get("pages") else { return Some(Vec::new()) };
    let names = said.as_array()?;
    let mut seen = HashSet::new();
    let found: Vec<_> = names
        .iter()
        .filter_map(Value::as_str)
        .flat_map(|name| pages_of(plugins, name))
        .filter(|key| seen.insert(key.clone()))
        .collect();
    (names.is_empty() || !found.is_empty()).then_some(found)
}

#[cfg(test)]
mod tests {
    use app_kernel::{Source, Status};
    use fuyu_api::{Manifest, Words};
    use serde_json::json;

    use super::*;

    fn agents(id: &str) -> Plugin {
        let mut manifest = Manifest::new(
            id.into(), "1.0.0".into(), "MIT".into(), Words::default(), Words::default(), "i.svg".into(),
        );
        for (kind, name) in [
            (Point::IslandPage, "main"),
            (Point::IslandPage, "detail"),
            (Point::Window, "popup"),
            (Point::Settings, "prefs"),
        ] {
            manifest.points.push(PointEntry::new(kind, name.into(), Words::default()));
        }
        Plugin {
            id: id.into(), runtime: manifest.runtime, version: manifest.version.clone(),
            official: false, source: Source::File, since: 1, manifest: Some(manifest.into()),
            folder: Default::default(), status: Status::Idle, slowed: false,
        }
    }

    fn resolve(plugins: &[Plugin], names: Value) -> Option<Vec<String>> {
        let mut header = PointEntry::new(Point::Header, "sync".into(), Words::default());
        header.extra.insert("pages".into(), names);
        only_on(&header, plugins).map(|keys| keys.iter().map(ToString::to_string).collect())
    }

    #[test]
    fn overlapping_names_keep_the_first_occurrence_of_each_declared_page() {
        let plugins = [agents("@a/agents"), agents("@b/agents")];
        let mixed = json!([
            "@b/agents#detail", "@missing/agents", "@a/agents", "@a/agents#main",
            "agents", "@b/agents#detail", "@a/agents#popup", 7,
        ]);
        assert_eq!(resolve(&plugins, mixed).unwrap(), [
            "@b/agents#detail", "@a/agents#main", "@a/agents#detail", "@b/agents#main",
        ]);
        assert_eq!(resolve(&plugins, json!(["@a/agents"])).unwrap(), ["@a/agents#main", "@a/agents#detail"]);
        assert_eq!(resolve(&plugins, json!(["@a/agents#main"])).unwrap(), ["@a/agents#main"]);
    }

    #[test]
    fn unavailable_or_unmatched_targets_never_create_a_global_header() {
        let mut plugins = [agents("@a/agents"), agents("@b/agents")];
        let invalid = json!([
            "@a/agents#popup", "@a/agents#prefs", "@a/agents#missing", "@a/agents#main#extra",
            "@missing/agents", "@missing/agents#main", "agents#main", "@a/agents#*", "*", "", false,
        ]);
        assert_eq!(resolve(&plugins, invalid), None);
        assert_eq!(resolve(&plugins, json!("agents")), None);
        assert_eq!(resolve(&plugins, json!([])), Some(Vec::new()));
        for status in [Status::Off { why: None }, Status::NotNeeded] {
            plugins[0].status = status;
            assert_eq!(resolve(&plugins, json!(["@a/agents", "@a/agents#main"])), None);
            assert_eq!(resolve(&plugins, json!(["agents"])).unwrap(), ["@b/agents#main", "@b/agents#detail"]);
        }
        plugins[0].status = Status::Idle;
        plugins[0].manifest = None;
        assert_eq!(resolve(&plugins, json!(["@a/agents", "@a/agents#main"])), None);
    }
}
