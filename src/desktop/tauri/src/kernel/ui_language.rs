use std::{fs, io, path::Path};

use serde::{Deserialize, Serialize};

use super::Locale;

pub(crate) const FILE_NAME: &str = "ui-language.json";
const FORMAT: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Saved {
    version: u32,
    locale: String,
}

pub(super) fn load(home: &Path) -> Option<Locale> {
    let saved: Saved = serde_json::from_slice(&fs::read(home.join(FILE_NAME)).ok()?).ok()?;
    (saved.version == FORMAT).then(|| Locale::parse(&saved.locale))
}

pub(super) fn save(home: &Path, locale: Locale) -> io::Result<()> {
    if load(home) == Some(locale) {
        return Ok(());
    }
    let text = serde_json::to_vec(&Saved { version: FORMAT, locale: locale.code().to_owned() })?;
    fs::create_dir_all(home)?;
    crate::fs_write::replace_file(&home.join(FILE_NAME), &text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_the_page_worked_out_is_there_at_the_next_start() {
        let home = std::env::temp_dir().join(format!("fuyu-ui-language-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        assert_eq!(load(&home), None);
        for locale in [Locale::English, Locale::Chinese] {
            save(&home, locale).unwrap();
            assert_eq!(load(&home), Some(locale));
        }
        for damaged in ["", "{", r#"{"version":2,"locale":"en"}"#] {
            fs::write(home.join(FILE_NAME), damaged).unwrap();
            assert_eq!(load(&home), None, "{damaged}");
        }
        let _ = fs::remove_dir_all(&home);
    }
}
