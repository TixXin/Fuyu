use serde_json::{Value, json};

use super::*;
use crate::market::{Hosts, seal::Document};

fn plugin(id: &str, more: Value) -> Value {
    let name = id.rsplit('/').next().unwrap();
    let mut version = json!({
        "version": "1.0.0", "repository": "https://github.com/TixXin/fuyu", "commit": "0".repeat(40),
        "url": format!("https://example.com/{name}.fuyu"), "sha256": "1".repeat(64), "size": 10,
        "publishedAt": "2026-12-01T00:00:00Z", "title": { "zh": name, "en": name }, "summary": { "zh": "", "en": "" }, "icon": "puzzle",
    });
    version.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    json!({ "id": id, "publisher": { "github": "TixXin", "official": true }, "versions": [version] })
}

fn index(plugins: &[Value]) -> Index {
    let text = json!({
        "format": 4, "serial": 5, "generatedAt": "2026-12-20T00:00:00Z", "expires": "2026-12-30T00:00:00Z",
        "revokedSerial": 1, "plugins": plugins,
    });
    let index = Index::read(text.to_string().as_bytes(), Hosts::Any).unwrap();
    assert_eq!(index.listings.len(), plugins.len());
    index
}

fn company(index: &Index, id: &str, installed: &[&str], left: &[&str]) -> Company {
    let provided: Vec<&String> = installed.iter().filter_map(|id| index.get(id)).flat_map(|listing| &listing.releases[0].provides).collect();
    let scene = Scene {
        index,
        installed: installed.iter().copied().collect(),
        left: left.iter().copied().collect(),
        offers: &|service| provided.iter().any(|name| *name == service),
        picks: index.listings.iter().map(|listing| (listing.id.as_str(), &listing.releases[0])).collect(),
    };
    let listing = index.get(id).unwrap();
    scene.company(listing, &listing.releases[0])
}

fn ids(mates: &[Mate]) -> Vec<&str> {
    mates.iter().map(|mate| mate.id.as_str()).collect()
}

fn agents() -> Index {
    index(&[
        plugin("@fuyu/tea", json!({ "provides": ["agents/v1"], "parts": ["@fuyu/cup", "@fuyu/pot"] })),
        plugin("@fuyu/cup", json!({ "partOf": "@fuyu/tea" })),
        plugin("@fuyu/pot", json!({ "partOf": "@fuyu/tea" })),
        plugin("@fuyu/spoon", json!({ "partOf": "@fuyu/tea" })),
        plugin("@fuyu/kettle", json!({ "requires": ["agents/v1"] })),
    ])
}

#[test]
fn a_main_plugin_brings_the_parts_it_names_and_not_those_that_were_removed() {
    let index = agents();
    assert_eq!(ids(&company(&index, "@fuyu/tea", &[], &[]).after), ["@fuyu/cup", "@fuyu/pot"]);
    let less = company(&index, "@fuyu/tea", &["@fuyu/cup"], &["@fuyu/pot"]);
    assert!(less.before.is_empty() && less.after.is_empty());
}

#[test]
fn a_part_brings_its_main_plugin_first_and_the_other_parts_after() {
    let with = company(&agents(), "@fuyu/pot", &[], &[]);
    assert_eq!(with.before.iter().map(|mate| (mate.id.as_str(), mate.because)).collect::<Vec<_>>(), [("@fuyu/tea", Because::Head)]);
    assert_eq!(ids(&with.after), ["@fuyu/cup"]);
    assert!(company(&agents(), "@fuyu/pot", &["@fuyu/tea"], &[]).before.is_empty());
}

#[test]
fn what_it_cannot_do_without_comes_first_with_its_own_company() {
    let with = company(&agents(), "@fuyu/kettle", &[], &[]);
    assert_eq!(with.before.iter().map(|mate| (mate.id.as_str(), mate.because)).collect::<Vec<_>>(), [("@fuyu/tea", Because::Needed)]);
    assert_eq!(ids(&with.after), ["@fuyu/cup", "@fuyu/pot"]);
    assert_eq!(company(&agents(), "@fuyu/kettle", &["@fuyu/tea"], &[]), Company::default());
}

#[test]
fn a_service_nobody_offers_is_named_and_a_circle_ends() {
    let index = index(&[
        plugin("@fuyu/lonely", json!({ "requires": ["media/v1"] })),
        plugin("@fuyu/one", json!({ "provides": ["one/v1"], "requires": ["two/v1"] })),
        plugin("@fuyu/two", json!({ "provides": ["two/v1"], "requires": ["one/v1"] })),
        plugin("@fuyu/orphan", json!({ "partOf": "@else/gone" })),
    ]);
    assert_eq!(company(&index, "@fuyu/lonely", &[], &[]).lacking, ["media/v1"]);
    assert_eq!(ids(&company(&index, "@fuyu/one", &[], &[]).before), ["@fuyu/two"]);
    assert_eq!(company(&index, "@fuyu/orphan", &[], &[]).lacking, ["@else/gone"]);
}

#[test]
fn what_helps_is_offered_until_it_is_there() {
    let index = index(&[
        plugin("@fuyu/book", json!({ "betterWith": [{ "service": "ai/v1", "zh": "起标题", "en": "Names notes" }, { "service": "none/v1", "zh": "无", "en": "None" }] })),
        plugin("@fuyu/pen", json!({ "provides": ["ai/v1"] })),
    ]);
    let better = company(&index, "@fuyu/book", &[], &[]).better;
    assert_eq!(better[0].from.as_ref().unwrap().0, "@fuyu/pen");
    assert_eq!((better[0].why.zh.as_str(), better[0].here), ("起标题", false));
    assert!(better[1].from.is_none() && !better[1].here);
    assert!(company(&index, "@fuyu/book", &["@fuyu/pen"], &[]).better[0].here);
}
