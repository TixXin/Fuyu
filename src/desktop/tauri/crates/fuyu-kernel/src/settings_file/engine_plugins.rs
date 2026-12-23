use std::{fs, io::ErrorKind, path::Path};

use crate::builtins::{self, builtins_file};

const PLUGINS_DIR: &str = "plugins-v3";
const PLUGINS_FILE: &str = "plugins.yml";
const PACKAGES_DIR: &str = "packages";
const MANIFEST: &str = "package.json";
const REGISTERS_ENGINES: [&str; 2] = ["translator.engines", "translatorEngines"];

pub fn may_be_running(home: &Path) -> bool {
    let dir = home.join(PLUGINS_DIR);
    let text = match fs::read_to_string(dir.join(PLUGINS_FILE)) {
        Ok(text) => text,
        Err(error) => return error.kind() != ErrorKind::NotFound,
    };
    let Some(enabled) = builtins_file::enabled_entries(&text) else { return true };
    let builtin = builtins::catalog();
    enabled.into_iter().filter(|(id, _)| !builtin.iter().any(|plugin| plugin.id == *id)).any(|(id, source)| {
        let package = dir.join(PACKAGES_DIR).join(id);
        match fs::read_to_string(package.join(MANIFEST)) {
            Ok(manifest) => registers_engines(&package, &manifest),
            Err(error) if error.kind() == ErrorKind::NotFound => source.is_none_or(|source| source == "dev"),
            Err(_) => true,
        }
    })
}

fn registers_engines(package: &Path, manifest: &str) -> bool {
    let named = |text: &str| REGISTERS_ENGINES.iter().any(|name| text.contains(name));
    let host = || {
        let manifest: serde_json::Value = serde_json::from_str(manifest).ok()?;
        fs::read_to_string(package.join(manifest.get("fuyu")?.get("host")?.as_str()?)).ok()
    };
    named(manifest) || host().is_some_and(|text| named(&text))
}
