use app_kernel::Preferences;

use crate::{Desk, Source, tests::{lock, source::{Told, facts}}};

#[test]
fn an_unsupported_source_does_not_claim_to_have_an_empty_roster() {
    let told = Told::default();
    let source: &dyn Source = &told;
    assert!(source.plugin_states().is_none());
    *lock(&told.facts) = facts();
    assert!(source.plugin_states().is_none());
    assert!(told.take().is_empty());
}

#[test]
fn the_desk_has_no_plugin_snapshot_until_the_kernel_is_ready() {
    let home = tempfile::tempdir().unwrap();
    let kept = Preferences::open(home.path().join("settings.json")).0;
    let desk = Desk::new(kept);
    let source: &dyn Source = &desk;
    assert!(source.plugin_states().is_none());
}
