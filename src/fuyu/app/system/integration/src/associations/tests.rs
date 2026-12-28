use std::collections::{BTreeMap, BTreeSet};

use app_system_base::{Code, contract::Contract, oneshot::wait};
use fuyu_system_integration::shell::{FakeShellIntegration, ShellIntegrationV1};

use super::{
    open_with::{CLASS, Classes, may_stay, to_add},
    *,
};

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

const COMMAND: &str = r#""C:\Fuyu\fuyu.exe" "%1""#;

#[derive(Default)]
struct Kept(BTreeMap<(String, String), String>);

impl Kept {
    fn put(mut self, key: &str, name: &str, value: &str) -> Self {
        self.0.insert((key.to_owned(), name.to_owned()), value.to_owned());
        self
    }

    fn runs(self, class: &str, command: &str) -> Self {
        self.put(&format!(r"{class}\shell\open\command"), "", command)
    }

    fn lists(self, ext: &str, class: &str) -> Self {
        self.put(&format!(r"{ext}\OpenWithProgids"), class, "")
    }

    fn picks(self, ext: &str, class: &str) -> Self {
        let kept = r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts";
        self.put(&format!(r"{kept}\{ext}\UserChoice"), "ProgId", class)
    }
}

impl Classes for Kept {
    fn chosen(&self, key: &str) -> Option<String> {
        self.0.get(&(key.to_owned(), "ProgId".to_owned())).cloned()
    }

    fn text(&self, class: &str) -> Option<String> {
        self.0.get(&(class.to_owned(), String::new())).cloned()
    }

    fn values(&self, class: &str) -> Vec<String> {
        let names = self.0.keys().filter(|(key, name)| key == class && !name.is_empty());
        names.map(|(_, name)| name.clone()).collect()
    }

    fn subkeys(&self, class: &str) -> Vec<String> {
        let under = format!(r"{class}\");
        let below = self.0.keys().filter_map(|(key, _)| key.strip_prefix(&under)?.split('\\').next());
        below.map(str::to_owned).collect::<BTreeSet<_>>().into_iter().collect()
    }
}

fn two_programs() -> Kept {
    Kept::default().runs("Editor", "editor.exe").runs("Viewer", "viewer.exe")
}

#[test]
fn a_type_is_listed_only_where_the_program_that_opens_it_stays_the_same() {
    let cases = [
        ("nothing else opens it", false, two_programs()),
        ("one program is listed", false, two_programs().lists(".book", "Editor")),
        ("one program is the default", false, two_programs().put(".book", "", "Editor")),
        ("the default is listed too", false, two_programs().put(".book", "", "Editor").lists(".book", "editor")),
        ("two programs are listed", true, two_programs().lists(".book", "Editor").lists(".book", "Viewer")),
        ("a default and another program", true, two_programs().put(".book", "", "Editor").lists(".book", "Viewer")),
        ("the second program is gone", false, two_programs().lists(".book", "Editor").lists(".book", "Gone")),
        (
            "the second program never becomes the default",
            false,
            two_programs()
                .put("Viewer", "AllowSilentDefaultTakeOver", "")
                .lists(".book", "Editor")
                .lists(".book", "Viewer"),
        ),
        (
            "the second program is the old Fuyu",
            false,
            two_programs()
                .runs("Fuyu.File.Open", "old.exe")
                .lists(".book", "Editor")
                .lists(".book", "Fuyu.File.Open"),
        ),
        ("the user chose a program", true, two_programs().picks(".book", "Editor")),
        ("the chosen program is gone", false, two_programs().picks(".book", "Gone").lists(".book", "Editor")),
        ("the user chose Fuyu", true, two_programs().picks(".book", CLASS)),
    ];
    let types = [".book".to_owned()];
    for (name, joins, kept) in cases {
        for kept in [Kept(kept.0.clone()), kept.runs(CLASS, COMMAND).lists(".book", CLASS)] {
            match to_add(&kept, &types, COMMAND) {
                Ok(added) => assert!(joins && added == [".book"], "{name}"),
                Err(error) => assert!(!joins && error.code == Code::Unsupported, "{name}"),
            }
            assert_eq!(may_stay(&kept, ".book", COMMAND), joins, "{name}");
        }
    }
}

#[test]
fn one_type_that_cannot_be_listed_keeps_the_others_out_too() {
    let kept = two_programs().lists(".page", "Editor").lists(".page", "Viewer").lists(".book", "Editor");
    assert_eq!(to_add(&kept, &[".page".to_owned()], COMMAND).unwrap(), [".page"]);
    assert!(to_add(&kept, &[".page".to_owned(), ".book".to_owned()], COMMAND).is_err());
}

#[test]
fn action_files_are_listed_only_while_nothing_opens_them() {
    let ext = ".fuyuaction";
    let types = [ext.to_owned()];
    assert_eq!(to_add(&Kept::default(), &types, COMMAND).unwrap(), [ext]);
    assert!(may_stay(&Kept::default(), ext, COMMAND));

    let installed = Kept::default().put(ext, "", "Fuyu Action").runs("Fuyu Action", COMMAND);
    assert!(to_add(&installed, &types, COMMAND).unwrap().is_empty());
    assert!(!may_stay(&installed, ext, COMMAND));

    let elsewhere = Kept::default().put(ext, "", "Fuyu Action").runs("Fuyu Action", "another.exe");
    assert!(to_add(&elsewhere, &types, COMMAND).is_err());
}
