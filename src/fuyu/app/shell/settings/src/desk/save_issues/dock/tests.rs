use app_shell_core::pages::layout::Dock::{Left, Right, Top};
use fuyu_api::PluginRuntime::{Node, Rust};

use super::{DockAction, DockChange, DockReceipt, SaveIssues, SaveOutcome, SaveTarget};

const PAGE: &str = "@one/harbor#pier/east#desk";

fn change(action: DockAction) -> SaveTarget {
    SaveTarget::Dock(DockChange::new(PAGE, Some(Rust), Right, Left, action))
}

#[test]
fn only_a_complete_unambiguous_key_can_refer_to_a_page() {
    let read = |key| DockChange::new(key, Some(Rust), Top, Left, DockAction::Save);
    assert_eq!(read(PAGE).page.as_deref(), Some(PAGE));
    let long = format!("{PAGE}{}", "x".repeat(257));
    for key in ["", "fuyu#home", "@one/harbor#", "@one/harbor#../pier", "@one/harbor#dock\n", &long] {
        let invalid = read(key);
        assert_eq!(invalid.page, None);
        assert!(!invalid.same_page(&invalid));
    }
    let other = DockChange::new(PAGE, Some(Node), Top, Left, DockAction::Save);
    assert!(!read(PAGE).same_page(&other));
    let home = DockChange::new("fuyu#home", None, Top, Right, DockAction::Restore);
    assert_eq!(home.page.as_deref(), Some("fuyu#home"));
    assert_eq!(DockChange::new(PAGE, None, Top, Right, DockAction::Undo).page, None);
}

#[test]
fn a_later_save_cannot_dismiss_an_earlier_rejection_or_unknown_write() {
    for late in [false, true] {
        for (receipt, expected) in [
            (DockReceipt::Full, SaveOutcome::NotWritten),
            (DockReceipt::Unchanged, SaveOutcome::NotWritten),
            (DockReceipt::Changed, SaveOutcome::NeedsCheck),
            (DockReceipt::SidesChanged, SaveOutcome::NeedsCheck),
            (DockReceipt::Unverified, SaveOutcome::NeedsCheck),
            (DockReceipt::Unknown, SaveOutcome::Unknown),
        ] {
            let log = SaveIssues::default();
            let mut first = Some(log.window().begin(change(DockAction::Undo)));
            let old = first.as_ref().unwrap().id();
            if !late {
                first.take().unwrap().finish_dock(receipt, None);
            }
            let stale = log.view();
            let newer = log.window().begin(change(DockAction::Save));
            let new = newer.id();
            assert_ne!(old.window(), new.window());
            assert!(!log.acknowledge_shown(&log.view(), &old));
            newer.finish_dock(DockReceipt::Saved, None);
            if let Some(first) = first {
                first.finish_dock(receipt, None);
            }
            let shown = log.view();
            assert_eq!(shown.entries.len(), 2);
            assert_eq!(shown.entries[0].outcome, Some(expected));
            assert_eq!(shown.entries[0].dock_record().unwrap().receipt, receipt);
            assert_eq!(shown.entries[0].dock().unwrap().action, DockAction::Undo);
            assert_eq!(shown.entries[1].outcome, Some(SaveOutcome::Saved));
            assert!(!log.acknowledge(&old));
            assert!(log.retry_target(&old).is_none());
            assert!(!log.acknowledge_shown(&stale, &old));
            assert!(!log.acknowledge_shown(&shown, &new));
            assert!(!SaveIssues::default().acknowledge_shown(&shown, &old));
            assert!(log.acknowledge_shown(&shown, &old));
            assert!(!log.acknowledge_shown(&shown, &old));
            assert_eq!(log.view().entries[0].id, new);
        }
    }
}

#[test]
fn a_generic_success_is_not_a_verified_dock_receipt() {
    let log = SaveIssues::default();
    log.window().begin(change(DockAction::Save)).finish(SaveOutcome::Saved);
    let shown = log.view();
    let entry = &shown.entries[0];
    assert_eq!(entry.outcome, Some(SaveOutcome::Unknown));
    assert_eq!(entry.dock_record().unwrap().receipt, DockReceipt::Unknown);
}

#[test]
fn a_verified_late_result_still_needs_review_when_overtaken() {
    let log = SaveIssues::default();
    let old = log.window().begin(change(DockAction::Restore));
    let newer = log.window().begin(change(DockAction::Save));
    newer.finish_dock(DockReceipt::Saved, None);
    old.finish_dock(DockReceipt::Saved, None);
    let shown = log.view();
    assert_eq!(shown.entries[0].outcome, Some(SaveOutcome::NeedsCheck));
    assert_eq!(shown.entries[1].outcome, Some(SaveOutcome::Saved));
    assert!(log.acknowledge_shown(&shown, &shown.entries[0].id));
    assert_eq!(log.view().entries[0].id, shown.entries[1].id);
}

#[test]
fn dropped_requests_and_evicted_records_still_count_once() {
    let log = SaveIssues::default();
    let window = log.window();
    let first = window.begin(change(DockAction::Restore));
    for _ in 0..SaveIssues::LIMIT {
        window.begin(change(DockAction::Save)).finish_dock(DockReceipt::Rejected, None);
    }
    let stale = log.view();
    assert_eq!(stale.omitted_pending, 1);
    drop(first);
    let full = log.view();
    assert_eq!((full.entries.len(), full.omitted, full.omitted_pending), (SaveIssues::LIMIT, 1, 0));
    drop(window.begin(change(DockAction::Undo)));
    let shown = log.view();
    assert_eq!(shown.omitted, 2);
    let last = shown.entries.last().unwrap();
    assert_eq!(last.outcome, Some(SaveOutcome::Unknown));
    assert_eq!(last.dock_record().unwrap().receipt, DockReceipt::Unknown);
    assert!(!log.acknowledge_omitted(&full));
    assert!(log.acknowledge_omitted(&shown));
    assert_eq!(log.view().entries.len(), SaveIssues::LIMIT);
}
