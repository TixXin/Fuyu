use std::{sync::Arc, task::{Context, Poll, Waker}};

use fuyu_api::{BoxFuture, Caller, Contract, Failure, Parts};

use super::{Dialog, DialogV1, FakeDialog, MAX_FILES, MAX_PATH_BYTES, OpenFiles, SaveFile};

fn ready<T>(mut reply: BoxFuture<'_, T>) -> T {
    match reply.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("the fake must answer immediately"),
    }
}

fn user() -> Caller {
    Caller::of(&Arc::from("sample")).with_by_user(true)
}

#[test]
fn the_same_wire_returns_all_files_one_folder_one_save_path_cancel_or_failure() {
    let fake = Arc::new(FakeDialog::default());
    let files = vec!["C:/照片/甲 图.png".to_owned(), "//nas/共享/乙 图.png".to_owned()];
    fake.push(Ok(Some(files.clone())));
    fake.push(Ok(Some(vec!["/Users/me/归档 目录".into()])));
    fake.push(Ok(Some(vec!["/Users/me/报告 1.tar.gz".into()])));
    fake.push(Ok(None));
    fake.push(Err(Failure::new("failed", "no picker")));
    let dialog = DialogV1::proxy(DialogV1::serve(fake));
    let many = OpenFiles::new().with_multiple(true);
    assert_eq!(ready(dialog.open_files(user(), many)), Ok(Some(files)));
    assert_eq!(ready(dialog.open_folder(user(), ())), Ok(Some("/Users/me/归档 目录".into())));
    assert_eq!(ready(dialog.save_file(user(), SaveFile::new("报告 1.tar.gz"))), Ok(Some("/Users/me/报告 1.tar.gz".into())));
    assert_eq!(ready(dialog.open_files(user(), OpenFiles::new())), Ok(None));
    assert!(ready(dialog.open_folder(user(), ())).unwrap_err().is("failed"));
    assert!(ready(dialog.open_folder(user(), ())).unwrap_err().is("not-ready"));
}

#[test]
fn invalid_requests_do_not_consume_a_choice() {
    let fake = FakeDialog::default();
    fake.push(Ok(None));
    assert!(ready(fake.open_folder(Caller::default(), ())).unwrap_err().is("unsupported"));
    for name in ["", "  ", ".", "..", ".. ", "/tmp/a", "a/../b", r"a\b", "C:file", r"\\nas\share", "a\0b", "a\nb"] {
        assert!(ready(fake.save_file(user(), SaveFile::new(name))).unwrap_err().is("bad-params"));
    }
    assert_eq!(ready(fake.save_file(user(), SaveFile::new(".env"))), Ok(None));
}

#[test]
fn missing_or_mistyped_fields_fail_before_the_dialog_opens() {
    let fake = Arc::new(FakeDialog::default());
    fake.push(Ok(None));
    let wire = DialogV1::serve(fake);
    for (method, body) in [
        ("open_files", r#"{"multiple":null}"#),
        ("open_files", r#"{"multiple":"yes"}"#),
        ("save_file", "{}"),
        ("save_file", r#"{"name":null}"#),
        ("save_file", r#"{"name":42}"#),
    ] {
        let result = ready(wire.call(user(), method, body.as_bytes().to_vec(), Parts::default()));
        assert!(result.unwrap_err().is("bad-params"));
    }
    assert_eq!(ready(wire.call(user(), "open_files", b"{}".to_vec(), Parts::default())).unwrap(), b"null");
}

#[test]
fn wrong_counts_and_oversize_answers_are_not_shortened() {
    let fake = FakeDialog::default();
    let pair = vec!["/a".into(), "/b".into()];
    for _ in 0..3 {
        fake.push(Ok(Some(pair.clone())));
    }
    assert!(ready(fake.open_files(user(), OpenFiles::new())).unwrap_err().is("bad-result"));
    assert!(ready(fake.open_folder(user(), ())).unwrap_err().is("bad-result"));
    assert!(ready(fake.save_file(user(), SaveFile::new("a"))).unwrap_err().is("bad-result"));
    let many = OpenFiles::new().with_multiple(true);
    fake.push(Ok(Some(vec![])));
    assert!(ready(fake.open_files(user(), many)).unwrap_err().is("bad-result"));
    for bad in ["relative", "C:no-drive-root", r"C:\not-normalized", "/a\0b"] {
        fake.push(Ok(Some(vec!["/a".into(), bad.into()])));
        assert!(ready(fake.open_files(user(), many)).unwrap_err().is("bad-result"));
    }
    fake.push(Ok(Some(vec!["/a".into(); MAX_FILES + 1])));
    fake.push(Ok(Some(vec![format!("/{}", "a".repeat(MAX_PATH_BYTES))])));
    for _ in 0..2 {
        assert!(ready(fake.open_files(user(), many)).unwrap_err().is("too-large"));
    }
}
