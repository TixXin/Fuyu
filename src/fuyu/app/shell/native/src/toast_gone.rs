use std::io;

#[cfg(windows)]
mod win;

#[cfg(any(windows, test))]
const AUMID_ROOT: &str = r"Software\Classes\AppUserModelId";

pub fn valid_aumid(id: &str) -> bool {
    let trimmed = id.trim();
    !trimmed.is_empty()
        && trimmed != "."
        && trimmed != ".."
        && !id.contains(['\\', '/', '\0'])
        && !id.chars().any(char::is_control)
}

#[cfg(any(windows, test))]
pub trait Store {
    fn clear_history(&self, id: &str);
    fn delete_subkey(&self, root: &str, id: &str) -> io::Result<()>;
}

#[cfg(any(windows, test))]
pub fn forget_with(store: &dyn Store, root: &str, id: &str) -> io::Result<()> {
    if !valid_aumid(id) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid AppUserModelId",
        ));
    }
    let root = root.trim_matches(['\\', '/']);
    if root.is_empty() || root.contains('\0') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid AppUserModelId registry root",
        ));
    }
    store.clear_history(id);
    store.delete_subkey(root, id)
}

pub fn forget(id: &str) -> io::Result<()> {
    if !valid_aumid(id) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid AppUserModelId",
        ));
    }
    #[cfg(windows)]
    {
        forget_with(&win::WindowsToastStore, AUMID_ROOT, id)
    }
    #[cfg(not(windows))]
    {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, collections::BTreeSet};

    use super::*;

    #[derive(Default)]
    struct FakeStore {
        cleared: RefCell<Vec<String>>,
        keys: RefCell<BTreeSet<String>>,
    }

    impl Store for FakeStore {
        fn clear_history(&self, id: &str) {
            self.cleared.borrow_mut().push(id.to_owned());
        }

        fn delete_subkey(&self, root: &str, id: &str) -> io::Result<()> {
            self.keys.borrow_mut().remove(&format!(r"{root}\{id}"));
            Ok(())
        }
    }

    #[test]
    fn rejects_empty_separators_dots_and_control_characters() {
        assert!(valid_aumid("com.tixxin.fuyu"));
        assert!(valid_aumid("com.tixxin.fuyu-next.dev"));
        for bad in ["", "   ", ".", "..", r"a\b", "a/b", r"\com.tixxin.fuyu", "com.tixxin\0fuyu", "a\nb"] {
            assert!(!valid_aumid(bad), "{bad:?}");
        }
    }

    #[test]
    fn clears_history_and_removes_only_matching_subkey() {
        let store = FakeStore::default();
        store.keys.borrow_mut().insert(format!(r"{AUMID_ROOT}\com.tixxin.fuyu"));
        store.keys.borrow_mut().insert(format!(r"{AUMID_ROOT}\other.app"));

        for bad in ["", r"..\AppUserModelId", "other/app", "."] {
            assert!(forget_with(&store, AUMID_ROOT, bad).is_err());
        }
        assert!(store.cleared.borrow().is_empty());
        assert_eq!(store.keys.borrow().len(), 2);

        forget_with(&store, AUMID_ROOT, "com.tixxin.fuyu").unwrap();
        assert_eq!(*store.cleared.borrow(), ["com.tixxin.fuyu"]);
        assert!(!store.keys.borrow().contains(&format!(r"{AUMID_ROOT}\com.tixxin.fuyu")));
        assert!(store.keys.borrow().contains(&format!(r"{AUMID_ROOT}\other.app")));

        forget_with(&store, AUMID_ROOT, "com.tixxin.fuyu").unwrap();
        assert!(forget_with(&store, "", "com.tixxin.fuyu").is_err());
    }
}
