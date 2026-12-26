use super::*;
use fuyu_api::Point;

#[test]
fn only_the_interrupted_view_waits_for_a_retry() {
    let folder = tempfile::tempdir().unwrap();
    let open = || Views::open(folder.path()).unwrap();
    let page = Surface::page("one");
    let mut first = open();
    assert_eq!(first.begin("a", &page, false).unwrap(), None);
    assert!(first.begin("b", &page, false).is_err());
    assert!(first.finish("b", &page, true).is_err());
    drop(first);
    let mut second = open();
    assert_eq!(second.reason("a", &Surface::new(Point::Widget, "one")), None);
    assert_eq!(second.reason("b", &page), None);
    assert_eq!(second.begin("a", &page, false).unwrap(), Some(Reason::Interrupted));
    second.begin("b", &page, false).unwrap();
    second.finish("b", &page, true).unwrap();
    assert_eq!(second.begin("a", &page, true).unwrap(), None);
    second.finish("a", &page, true).unwrap();
    assert_eq!(open().reason("a", &page), None);
}

#[test]
fn a_bad_reply_is_visible_immediately_and_a_clean_close_does_not_blame_another_view() {
    let folder = tempfile::tempdir().unwrap();
    let page = Surface::page("one");
    let mut views = Views::open(folder.path()).unwrap();
    views.begin("a", &page, false).unwrap();
    views.finish("a", &page, false).unwrap();
    let reason = views.reason("a", &page).unwrap();
    assert_eq!(reason, Reason::Invalid);
    assert!(reason.text(Lang::Zh).contains("重试"));
    assert!(reason.text(Lang::En).contains("retry"));
    views.begin("b", &page, false).unwrap();
    views.clean().unwrap();
    let again = Views::open(folder.path()).unwrap();
    assert_eq!(again.reason("a", &page), Some(Reason::Invalid));
    assert_eq!(again.reason("b", &page), None);
    assert!(!folder.path().join("crashes.json").exists());
}

#[test]
fn an_unsaved_begin_does_not_authorize_a_draw() {
    let folder = tempfile::tempdir().unwrap();
    let mut views = Views::open(folder.path()).unwrap();
    std::fs::create_dir(&views.file).unwrap();
    assert!(views.begin("a", &Surface::page("one"), false).is_err());
    assert!(views.finish("a", &Surface::page("one"), true).is_err());
}

#[test]
fn repeated_draw_failures_still_use_the_crash_ladder_and_leave_the_timer_file_alone() {
    use crate::revival::{Next, count};
    use app_shell_settings::Level;
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("crashes.json");
    let pending = folder.path().join("engine/timers.json");
    std::fs::create_dir_all(pending.parent().unwrap()).unwrap();
    std::fs::write(&pending, "[1]").unwrap();
    let page = Surface::page("a");
    for (attempt, expected) in [Next::Open, Next::Safe(Level::Official), Next::Safe(Level::Nothing)].into_iter().enumerate() {
        let mut views = Views::open(folder.path()).unwrap();
        assert_eq!(views.begin("one", &page, true).unwrap(), None);
        drop(views);
        assert_eq!(count(&file, 1_000_000 + attempt as i64).next, expected);
        let mut again = Views::open(folder.path()).unwrap();
        assert_eq!(again.begin("one", &page, false).unwrap(), Some(Reason::Interrupted));
        assert_eq!(std::fs::read_to_string(&pending).unwrap(), "[1]");
    }
}
