use std::sync::Arc;

use app_kernel::Preferences;
use app_kit::{Lang, Spec, Theme, install};
use gpui::{Entity, Modifiers, Role, TestAppContext, VisualTestContext, accesskit, point, px, size};

use super::{lock, source::{Told, facts}};
use crate::{Facts, FreshSettings, OpenFresh, Source, Target};

pub fn show(
    cx: &mut TestAppContext,
    target: Target,
    width: f32,
) -> (Arc<Told>, Entity<FreshSettings>, &mut VisualTestContext) {
    show_with(cx, facts(), target, width)
}

pub fn show_with(
    cx: &mut TestAppContext,
    facts: Facts,
    target: Target,
    width: f32,
) -> (Arc<Told>, Entity<FreshSettings>, &mut VisualTestContext) {
    let told = Arc::new(Told::default());
    *lock(&told.facts) = facts;
    let (shown, cx) = open_on(cx, Arc::clone(&told) as Arc<dyn Source>, target, width);
    (told, shown, cx)
}

pub fn open_on(
    cx: &mut TestAppContext,
    source: Arc<dyn Source>,
    target: Target,
    width: f32,
) -> (Entity<FreshSettings>, &mut VisualTestContext) {
    let spec = Spec {
        lang: Lang::En,
        ..Spec::default()
    };
    cx.update(|cx| install(Theme::new(&spec), cx));
    let folder = tempfile::tempdir().expect("a folder").keep();
    let opened = OpenFresh {
        source,
        kept: Preferences::open(folder.join("settings.json")).0,
        island: None,
    };
    let (shown, cx) = cx.add_window_view(move |window, cx| FreshSettings::new(opened, window, cx));
    cx.simulate_resize(size(px(width), px(900.0)));
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    cx.update(|window, cx| shown.update(cx, |shown, cx| shown.visit(target, window, cx)));
    cx.run_until_parked();
    (shown, cx)
}

pub fn nodes(cx: &mut VisualTestContext) -> Vec<accesskit::Node> {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.update(|window, _| {
        window
            .last_a11y_tree_update()
            .map(|tree| tree.nodes.iter().map(|(_, node)| node.clone()).collect())
            .unwrap_or_default()
    })
}

pub fn has(cx: &mut VisualTestContext, name: &str) -> bool {
    nodes(cx).iter().any(|node| node.label() == Some(name))
}

pub fn press(cx: &mut VisualTestContext, role: Role, name: &str) {
    press_where(cx, role, name, |label| label == name);
}

pub fn press_starting(cx: &mut VisualTestContext, role: Role, start: &str) {
    press_where(cx, role, start, |label| label.starts_with(start));
}

pub fn has_starting(cx: &mut VisualTestContext, start: &str) -> bool {
    nodes(cx).iter().any(|node| node.label().is_some_and(|label| label.starts_with(start)))
}

fn press_where(cx: &mut VisualTestContext, role: Role, name: &str, is_named: impl Fn(&str) -> bool) {
    let all = nodes(cx);
    let node = all
        .iter()
        .find(|node| node.role() == role && node.label().is_some_and(&is_named))
        .unwrap_or_else(|| {
            let known: Vec<_> = all.iter().filter_map(|node| node.label()).collect();
            panic!("no {role:?} named {name} among {known:?}")
        });
    let bounds = node.bounds().expect("it is somewhere");
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let centre = point(
        px(((bounds.x0 + bounds.x1) / 2.0 / scale) as f32),
        px(((bounds.y0 + bounds.y1) / 2.0 / scale) as f32),
    );
    cx.simulate_click(centre, Modifiers::default());
    cx.run_until_parked();
}

pub fn wait(cx: &mut VisualTestContext) {
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
}


pub fn changes(cx: &mut VisualTestContext) {
    press(cx, Role::Tab, "Changed settings");
    wait(cx);
}
