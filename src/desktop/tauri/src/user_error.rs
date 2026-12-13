pub(crate) use fuyu_base::user_error::{credential, UserError};

#[cfg(not(windows))]
pub(crate) use fuyu_base::user_error::unsupported;

#[cfg(not(windows))]
macro_rules! unsupported_commands {
    ($($name:ident),* $(,)?) => {
        $(
            #[tauri::command]
            pub fn $name() -> Result<(), crate::user_error::UserError> {
                Err(crate::user_error::unsupported())
            }
        )*
    };
}
#[cfg(not(windows))]
pub(crate) use unsupported_commands;

#[cfg(test)]
mod tests {
    use fuyu_base::user_error::known_codes;
    use std::{collections::BTreeSet, fs, path::Path};

    fn extract_codes(source: &str, file: &str) -> Result<Vec<String>, String> {
        let needle = concat!("UserError", "::new(");
        let mut codes = Vec::new();
        let mut rest = source;
        while let Some(at) = rest.find(needle) {
            let after = &rest[at + needle.len()..];
            let trimmed = after.trim_start();
            let Some(quoted) = trimmed.strip_prefix('"') else {
                let snippet: String = trimmed.chars().take(24).collect();
                return Err(format!("{file}: UserError::new must take a string literal code, found `{snippet}`"));
            };
            let end = quoted.find('"').ok_or_else(|| format!("{file}: unterminated string literal in UserError::new"))?;
            let code = &quoted[..end];
            if code != "plain" {
                codes.push(code.to_string());
            }
            rest = &quoted[end + 1..];
        }
        Ok(codes)
    }

    fn walk_rs(dir: &Path, codes: &mut BTreeSet<String>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk_rs(&path, codes);
            } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
                let text = fs::read_to_string(&path).unwrap();
                for code in extract_codes(&text, &path.display().to_string()).unwrap() {
                    codes.insert(code);
                }
            }
        }
    }

    #[test]
    fn variable_error_codes_are_rejected_and_every_code_is_in_user_error_codes_json() {
        assert_eq!(extract_codes(concat!("UserError", r#"::new("pluginsV3.builtinSave", "x")"#), "a.rs").unwrap(), vec!["pluginsV3.builtinSave"]);
        assert!(extract_codes(concat!("UserError", r#"::new(code, "x")"#), "a.rs").is_err());
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut found = BTreeSet::new();
        walk_rs(&root.join("src"), &mut found);
        if let Ok(entries) = fs::read_dir(root.join("crates")) {
            for entry in entries.flatten() {
                let src = entry.path().join("src");
                if src.is_dir() {
                    walk_rs(&src, &mut found);
                }
            }
        }
        assert_eq!(&found, known_codes());
    }
}
