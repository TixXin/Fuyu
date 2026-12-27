use super::*;

#[test]
fn a_retry_that_never_installs_preserves_the_pause_across_restarts() {
    let dir = tempfile::tempdir().unwrap();
    let open = || Disk::open(dir.path().to_owned());
    let page = Surface::page("one");
    let other = Surface::page("two");
    let instance = page.clone().with_instance(Some("second".into()));
    let mut first = open();
    first.begin("a", &page, false).unwrap();
    assert_eq!(first.begin("a", &other, false), Err(Problem::Write));
    drop(first);

    let mut next = open();
    assert_eq!(next.check("a", &page, false), Err(Problem::Interrupted));
    next.check("a", &other, false).unwrap();
    next.check("a", &instance, false).unwrap();
    next.check("b", &page, false).unwrap();
    next.check("a", &page, true).unwrap();
    assert_eq!(next.check("a", &page, false), Err(Problem::Interrupted));
    next.begin("a", &page, true).unwrap();
    assert_eq!(next.end("a", &other, false), Err(Problem::Write));
    next.end("a", &page, false).unwrap();
    next.begin("b", &page, false).unwrap();
    next.clean();
    drop(next);

    let mut reopened = open();
    assert_eq!(reopened.check("a", &page, false), Err(Problem::Interrupted));
    reopened.check("b", &page, false).unwrap();
    reopened.begin("a", &page, true).unwrap();
    drop(reopened);
    let mut again = open();
    assert_eq!(again.check("a", &page, false), Err(Problem::Interrupted));
    again.begin("a", &page, true).unwrap();
    again.end("a", &page, true).unwrap();
    open().check("a", &page, false).unwrap();
}

#[test]
fn a_read_error_does_not_replace_the_record_or_allow_an_automatic_retry() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("view-crashes.json");
    let page = Surface::page("main");
    let mut initial = Disk::open(dir.path().to_owned());
    initial.begin("a", &page, false).unwrap();
    drop(initial);
    let saved = std::fs::read(&file).unwrap();
    std::fs::write(&file, b"{").unwrap();
    let mut disk = Disk::open(dir.path().to_owned());
    assert_eq!(disk.check("a", &page, false), Err(Problem::Read));
    assert_eq!(disk.check("a", &page, true), Err(Problem::Read));
    assert_eq!(std::fs::read(&file).unwrap(), b"{");
    std::fs::write(&file, saved).unwrap();
    disk.check("b", &page, true).unwrap();
    assert_eq!(disk.check("a", &page, false), Err(Problem::Interrupted));
}

#[test]
fn a_failed_finish_can_be_cleared_before_the_next_page_without_losing_an_older_pause() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let away = dir.path().join("away");
    std::fs::create_dir(&data).unwrap();
    let mut initial = Disk::open(data.clone());
    let page = Surface::page("main");
    initial.begin("a", &page, false).unwrap();
    drop(initial);
    let mut disk = Disk::open(data.clone());
    disk.begin("b", &page, false).unwrap();
    std::fs::rename(&data, &away).unwrap();
    assert_eq!(disk.end("b", &page, true), Err(Problem::Write));
    std::fs::rename(&away, &data).unwrap();
    disk.begin("c", &page, false).unwrap();
    disk.end("c", &page, true).unwrap();
    disk.clean();
    let mut again = Disk::open(data);
    assert_eq!(again.check("a", &page, false), Err(Problem::Interrupted));
    again.check("b", &page, false).unwrap();
    again.check("c", &page, false).unwrap();
}
