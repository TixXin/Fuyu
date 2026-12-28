use app_system_base::{Code, contract::Contract, oneshot::wait};
use fuyu_system_integration::shell::{FakeShellIntegration, ShellIntegrationV1};

use super::*;

fn caller(by_user: bool) -> Caller {
    Caller::of(&Arc::from("reader")).with_by_user(by_user)
}

#[test]
fn only_user_initiated_and_routable_associations_reach_the_desktop() {
    let declared: Declared =
        Arc::new(|plugin, ext| plugin == "reader" && ext.is_none_or(|v| v == ".book"));
    let file = |ext: &str, pressed| {
        Offer::Types(vec![ext.to_owned()]).checked(&caller(pressed), &declared)
    };
    assert_eq!(file(".book", false).unwrap_err().code, Code::Unsupported);
    assert_eq!(file(".other", true).unwrap_err().code, Code::Unsupported);
    for invalid in [".exe", ".fuyu", ".fuyuplug", ".a/b", ".a\\b", "book", "."] {
        assert_eq!(file(invalid, true).unwrap_err().code, Code::Invalid);
    }
    let anything: Declared = Arc::new(|_, _| true);
    assert_eq!(
        Offer::Types(vec![".book".into(), ".JSON".into()])
            .checked(&caller(true), &anything)
            .unwrap_err()
            .code,
        Code::Invalid
    );
    assert_eq!(file(".BOOK", true).unwrap(), [".book"]);
    assert!(
        Offer::Scheme("http".into())
            .checked(&caller(true), &declared)
            .is_err()
    );
    assert!(
        Offer::Scheme("fuyu".into())
            .checked(&caller(true), &declared)
            .is_ok()
    );
}

#[test]
fn the_fake_records_once_without_opening_an_application() {
    let fake = Arc::new(FakeShellIntegration::default());
    let shell = ShellIntegrationV1::proxy(ShellIntegrationV1::serve(fake.clone()));
    assert!(wait(shell.url_scheme(caller(false), "fuyu".into())).is_err());
    wait(shell.url_scheme(caller(true), "Fuyu".into())).unwrap();
    wait(shell.file_types(caller(true), vec![".book".into(), ".BOOK".into()])).unwrap();
    let (schemes, extensions) = fake.registered();
    assert_eq!(schemes, ["fuyu"]);
    assert_eq!(extensions, [".book"]);
    assert!(fake.opened().is_empty());
}
