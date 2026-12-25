use std::collections::HashSet;

use app_system_base::path::from_slash;

pub(super) fn of(written: &str) -> Option<String> {
    let path = from_slash(written);
    path.file_name()
        .map(|name| name.to_string_lossy().replace(['/', '\\'], "_"))
}

fn fold_key(name: &str) -> String {
    #[cfg(target_os = "macos")]
    {
        app_system_base::files::fold_name(name)
    }
    #[cfg(not(target_os = "macos"))]
    {
        name.to_lowercase()
    }
}

#[derive(Default)]
pub(super) struct Taken(HashSet<String>);

impl Taken {
    pub(super) fn free(&mut self, name: String, folder: bool) -> String {
        if self.0.insert(fold_key(&name)) {
            return name;
        }
        let (stem, ending) = match name.rfind('.') {
            Some(dot) if dot > 0 && dot + 1 < name.len() && !folder => name.split_at(dot),
            _ => (name.as_str(), ""),
        };
        let mut number = 1u32;
        loop {
            let numbered = format!("{stem} ({number}){ending}");
            if self.0.insert(fold_key(&numbered)) {
                return numbered;
            }
            number += 1;
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn nfc_and_nfd_names_do_not_collide_on_macos() {
        let mut taken = Taken::default();
        assert_eq!(taken.free("Caf\u{00e9}.txt".into(), false), "Caf\u{00e9}.txt");
        assert_eq!(
            taken.free("CAFE\u{0301}.txt".into(), false),
            "CAFE\u{0301} (1).txt"
        );
    }
}
