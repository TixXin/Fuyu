use std::{cell::RefCell, collections::BTreeMap, path::Path};

use super::*;

#[derive(Default)]
struct Kept {
    values: RefCell<BTreeMap<(String, String), String>>,
    writes: RefCell<usize>,
    announced: RefCell<usize>,
}

impl Kept {
    fn put(&self, key: &str, name: &str, value: &str) {
        self.values.borrow_mut().insert((key.to_owned(), name.to_owned()), value.to_owned());
    }

    fn all(&self) -> Vec<String> {
        self.values.borrow().iter().map(|((key, name), value)| format!("{key}|{name}|{value}")).collect()
    }
}

impl Classes for Kept {
    fn read(&self, key: &str, name: &str) -> Option<String> {
        self.values.borrow().get(&(key.to_owned(), name.to_owned())).cloned()
    }

    fn write(&self, key: &str, name: &str, value: &str) -> io::Result<()> {
        *self.writes.borrow_mut() += 1;
        self.put(key, name, value);
        Ok(())
    }

    fn remove_value(&self, key: &str, name: &str) -> io::Result<()> {
        self.values.borrow_mut().remove(&(key.to_owned(), name.to_owned()));
        Ok(())
    }

    fn remove_key(&self, key: &str) -> io::Result<()> {
        let under = format!(r"{key}\");
        self.values.borrow_mut().retain(|(held, _), _| held != key && !held.starts_with(&under));
        Ok(())
    }

    fn announce(&self) {
        *self.announced.borrow_mut() += 1;
    }
}

#[test]
fn links_and_actions_are_written_as_the_old_version_wrote_them_and_only_when_they_differ() {
    let kept = Kept::default();
    let program = Path::new(r"C:\Fake\Fuyu\fuyu.exe");
    offer(&kept, program).unwrap();
    assert_eq!(
        kept.all(),
        [
            r"Software\Classes\Fuyu.ActionFile||Fuyu Action",
            r#"Software\Classes\Fuyu.ActionFile\shell\open\command||"C:\Fake\Fuyu\fuyu.exe" "%1""#,
            r"Software\Classes\fuyu||URL:Fuyu Protocol",
            r"Software\Classes\fuyu|URL Protocol|",
            r#"Software\Classes\fuyu\shell\open\command||"C:\Fake\Fuyu\fuyu.exe" "%1""#,
        ]
    );
    let written = *kept.writes.borrow();
    offer(&kept, program).unwrap();
    assert_eq!(*kept.writes.borrow(), written);
    offer(&kept, Path::new(r"D:\Moved\fuyu.exe")).unwrap();
    assert_eq!(kept.read(LINKS_COMMAND, "").unwrap(), r#""D:\Moved\fuyu.exe" "%1""#);
    assert_eq!(*kept.announced.borrow(), 0);
}

#[test]
fn starting_takes_fuyu_off_json_files_and_leaves_every_other_program_there() {
    let kept = Kept::default();
    let program = Path::new(r"C:\Fake\Fuyu\fuyu.exe");
    offer(&kept, program).unwrap();
    let clean = kept.all();
    let theirs = r"Software\Classes\.json\OpenWithProgids|Other.Program|";
    kept.put(r"Software\Classes\.json\OpenWithProgids", "Other.Program", "");
    kept.put(r"Software\Classes\.json\OpenWithProgids", "Fuyu.ActionFile", "");
    offer(&kept, program).unwrap();
    assert_eq!(kept.all(), [vec![theirs.to_owned()], clean].concat());
    offer(&kept, program).unwrap();
    assert_eq!(*kept.announced.borrow(), 1);
}

#[test]
fn only_what_points_at_this_program_is_taken_away() {
    let kept = Kept::default();
    let program = Path::new(r"C:\Fake\Fuyu\fuyu.exe");
    kept.put(r"Software\Classes\.json\OpenWithProgids", "Other.Program", "");
    offer(&kept, program).unwrap();
    kept.put(r"Software\Classes\.json\OpenWithProgids", "Fuyu.ActionFile", "");
    forget(&kept, Path::new(r"D:\Another\fuyu.exe")).unwrap();
    assert_eq!(kept.all().len(), 7);
    forget(&kept, program).unwrap();
    assert_eq!(kept.all(), [r"Software\Classes\.json\OpenWithProgids|Other.Program|"]);
}

#[test]
fn a_walk_with_a_pretend_home_leaves_the_registry_alone() {
    assert!(pretending(|name| (name == USER_HOME).then(|| "C:/fake".into())));
    assert!(!pretending(|_| None) && !pretending(|_| Some(OsString::new())));
}
