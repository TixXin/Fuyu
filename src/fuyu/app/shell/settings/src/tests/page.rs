use std::{sync::Arc, time::Duration};

use app_kernel::Allowed;
use app_kit::{Lang, Theme, install};
use gpui::{
    AppContext, Context, Entity, IntoElement, Modifiers, ParentElement, Render, Styled,
    TestAppContext, VisualTestContext, Window, accesskit, div, point, px, size,
};

use super::{Fake, lock, sample};
use crate::{SettingsPage, Word};

struct Host(Entity<SettingsPage>);

impl Render for Host {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        app_kit::stage(Theme::of(cx), div().size_full().child(self.0.clone()))
    }
}

fn show(cx: &mut TestAppContext, fake: Arc<Fake>) -> &mut VisualTestContext {
    cx.update(|cx| install(Theme::new(&Default::default()), cx));
    let (_, cx) =
        cx.add_window_view(|window, cx| Host(cx.new(|cx| SettingsPage::new(fake, window, cx))));
    cx.simulate_resize(size(px(360.0), px(600.0)));
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    cx
}

fn nodes(cx: &mut VisualTestContext) -> Vec<accesskit::Node> {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.update(|window, _| {
        window
            .last_a11y_tree_update()
            .map(|tree| tree.nodes.iter().map(|(_, node)| node.clone()).collect())
            .unwrap_or_default()
    })
}

fn said(cx: &mut VisualTestContext, start: &str) -> bool {
    nodes(cx)
        .iter()
        .any(|node| node.label().is_some_and(|label| label.starts_with(start)))
}

fn press(cx: &mut VisualTestContext, name: &str) {
    let bounds = nodes(cx)
        .iter()
        .filter(|node| node.label() == Some(name))
        .find_map(|node| {
            let pressable = node.toggled().is_some() || node.role() == accesskit::Role::Button;
            node.bounds().filter(|_| pressable)
        })
        .unwrap_or_else(|| panic!("nothing to press is named {name}"));
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let centre = point(
        px(((bounds.x0 + bounds.x1) / 2.0 / scale) as f32),
        px(((bounds.y0 + bounds.y1) / 2.0 / scale) as f32),
    );
    cx.simulate_click(centre, Modifiers::default());
    cx.run_until_parked();
}

fn filled() -> Arc<Fake> {
    let fake = Arc::new(Fake::default());
    *lock(&fake.entries) = sample();
    fake
}

#[gpui::test]
fn turning_a_switch_stores_it_and_turning_it_back_forgets_it(cx: &mut TestAppContext) {
    let fake = filled();
    let cx = show(cx, Arc::clone(&fake));
    press(cx, "中sound");
    press(cx, "中sound");
    assert_eq!(
        *lock(&fake.written),
        [
            ("first".into(), "sound".into(), Some(false.into())),
            ("first".into(), "sound".into(), None),
        ]
    );
}

#[gpui::test]
fn a_refused_write_is_said_and_the_stored_value_comes_back(cx: &mut TestAppContext) {
    let fake = filled();
    *lock(&fake.refuses) = true;
    let cx = show(cx, Arc::clone(&fake));
    press(cx, "中sound");
    assert!(said(cx, Word::NotSaved.text(Lang::Zh)));
    assert!(lock(&fake.written).is_empty());
}

#[gpui::test]
fn with_nothing_to_set_the_page_says_so(cx: &mut TestAppContext) {
    let cx = show(cx, Arc::new(Fake::default()));
    assert!(said(cx, Word::Nothing.text(Lang::Zh)));
}

fn asking() -> (Arc<Fake>, Allowed, Allowed) {
    let asks = Allowed {
        hosts: ["api.example.com".to_owned()].into(),
        ..Allowed::default()
    };
    let allowed = Allowed {
        local_network: true,
        ..Allowed::default()
    };
    let mut only = super::entry("third", Vec::new());
    only.asks = asks.clone();
    only.allowed = allowed.clone();
    let fake = Arc::new(Fake::default());
    *lock(&fake.entries) = vec![only];
    (fake, asks, allowed)
}

#[gpui::test]
fn allowing_passes_exactly_what_was_shown(cx: &mut TestAppContext) {
    let (fake, asks, _) = asking();
    let cx = show(cx, Arc::clone(&fake));
    press(cx, Word::Allow.text(Lang::Zh));
    assert_eq!(*lock(&fake.granted), [("allow", "third".into(), asks)]);
}

#[gpui::test]
fn taking_access_back_is_asked_twice(cx: &mut TestAppContext) {
    let (fake, _, allowed) = asking();
    let cx = show(cx, Arc::clone(&fake));
    press(cx, Word::TakeBack.text(Lang::Zh));
    assert!(lock(&fake.granted).is_empty());
    cx.executor().advance_clock(Duration::from_secs(1));
    press(cx, Word::ReallyTakeBack.text(Lang::Zh));
    assert_eq!(*lock(&fake.granted), [("forbid", "third".into(), allowed)]);
}

#[gpui::test]
fn a_refused_grant_is_said(cx: &mut TestAppContext) {
    let (fake, _, _) = asking();
    *lock(&fake.refuses) = true;
    let cx = show(cx, Arc::clone(&fake));
    press(cx, Word::Allow.text(Lang::Zh));
    assert!(said(cx, Word::NotSaved.text(Lang::Zh)));
}
