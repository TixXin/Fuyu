use std::{
    ffi::OsString,
    path::{Component, Path, PathBuf},
};

use fuyu_base::user_error::UserError;
use plugin_base::NodeVersion;
use serde_json::Value;

use super::plugin_link::chinese;
use crate::builtins::{self, builtins_file};

pub const CONFIG: &str = "plugins.yml";
const OLD_SPACE_MB: u32 = 96;

#[derive(Debug, Clone, PartialEq)]
pub struct HostFiles {
    pub script: PathBuf,
    pub builtins: PathBuf,
    pub bundled: bool,
}

#[derive(Debug, Clone)]
pub struct Launch {
    pub node: PathBuf,
    pub version: NodeVersion,
    pub dir: PathBuf,
    pub files: HostFiles,
    pub env: Vec<(OsString, OsString)>,
}

pub fn valid_id(id: &str) -> bool {
    let plain_part = |part: &str| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && !part.ends_with('.')
            && !part.contains('~')
            && part.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    };
    let parts: Vec<&str> = id.split('/').collect();
    match parts.as_slice() {
        [single] => plain_part(single),
        [scope, name] => scope.strip_prefix('@').is_some_and(plain_part) && plain_part(name),
        _ => false,
    }
}

pub fn ids_in(value: &Value, key: &str) -> Vec<String> {
    let mut ids: Vec<String> = value
        .get(key)
        .and_then(Value::as_array)
        .map(|list| list.iter().filter_map(Value::as_str).filter(|id| valid_id(id)).map(str::to_owned).collect())
        .unwrap_or_default();
    ids.sort();
    ids.dedup();
    ids
}

fn under(root: &Path, id: &str) -> PathBuf {
    id.split('/').fold(root.to_path_buf(), |path, part| path.join(part))
}

pub fn host_root(files: &HostFiles, dev_root: &Path) -> PathBuf {
    if files.bundled {
        files.script.parent().and_then(Path::parent).map_or_else(|| files.script.clone(), Path::to_path_buf)
    } else {
        dev_root.to_path_buf()
    }
}

pub fn plain_path(path: &Path) -> PathBuf {
    let Some(text) = path.to_str() else {
        return path.to_path_buf();
    };
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        if rest.as_bytes().get(1) == Some(&b':') {
            return PathBuf::from(rest);
        }
    }
    path.to_path_buf()
}

fn canonical_variant(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }
    let resolved = match std::fs::canonicalize(path) {
        Ok(found) => plain_path(&found),
        Err(_) => {
            let mut found = None;
            for ancestor in path.ancestors().skip(1) {
                if let Ok(canon) = std::fs::canonicalize(ancestor) {
                    if let Ok(tail) = path.strip_prefix(ancestor) {
                        found = Some(plain_path(&canon).join(tail));
                    }
                    break;
                }
            }
            found?
        }
    };
    (resolved != path).then_some(resolved)
}

fn normalized_components(path: &Path, case_insensitive: bool) -> Option<Vec<String>> {
    let plain = plain_path(path);
    let mut list = Vec::new();
    for component in plain.components() {
        match component {
            Component::Prefix(prefix) => {
                let text = prefix.as_os_str().to_str()?;
                list.push(if case_insensitive { text.to_lowercase() } else { text.to_owned() });
            }
            Component::RootDir => list.push("/".into()),
            Component::Normal(seg) => {
                let text = seg.to_str()?;
                list.push(if case_insensitive { text.to_lowercase() } else { text.to_owned() });
            }
            Component::CurDir => {}
            Component::ParentDir => return None,
        }
    }
    Some(list)
}

pub fn is_strictly_inside(child: &Path, parent: &Path, case_insensitive: bool) -> bool {
    let (Some(child_parts), Some(parent_parts)) = (normalized_components(child, case_insensitive), normalized_components(parent, case_insensitive)) else {
        return false;
    };
    child_parts.len() > parent_parts.len() && child_parts[..parent_parts.len()] == parent_parts[..]
}

fn ensure_non_symlink_dir(path: &Path) -> Result<(), String> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(format!("refusing symbolic link directory {}", path.display()));
            }
            if !meta.is_dir() {
                return Err(format!("{} is not a directory", path.display()));
            }
            Ok(())
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            std::fs::create_dir(path).map_err(|create_err| format!("could not create {}: {create_err}", path.display()))?;
            let meta = std::fs::symlink_metadata(path).map_err(|stat_err| format!("could not verify {}: {stat_err}", path.display()))?;
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(format!("{} is not a plain directory", path.display()));
            }
            Ok(())
        }
        Err(err) => Err(format!("could not inspect {}: {err}", path.display())),
    }
}

pub fn prepare_verified_plugin_dirs(base_dir: &Path, id: &str) -> Result<(PathBuf, PathBuf), String> {
    if !valid_id(id) {
        return Err(format!("refusing invalid restricted plugin id {id:?}"));
    }
    let canon_base = std::fs::canonicalize(base_dir).map(|p| plain_path(&p)).map_err(|err| format!("could not canonicalize plugins directory {}: {err}", base_dir.display()))?;
    let case_insensitive = cfg!(any(windows, target_os = "macos"));

    let data_root = base_dir.join("data");
    ensure_non_symlink_dir(&data_root)?;
    let canon_data_root = std::fs::canonicalize(&data_root).map(|p| plain_path(&p)).map_err(|err| format!("could not canonicalize {}: {err}", data_root.display()))?;
    if !is_strictly_inside(&canon_data_root, &canon_base, case_insensitive) {
        return Err(format!("data root {} escapes {}", canon_data_root.display(), canon_base.display()));
    }

    let mut data_cursor = data_root.clone();
    for part in id.split('/') {
        data_cursor.push(part);
        ensure_non_symlink_dir(&data_cursor)?;
    }
    let canon_plugin_data = std::fs::canonicalize(&data_cursor).map(|p| plain_path(&p)).map_err(|err| format!("could not canonicalize {}: {err}", data_cursor.display()))?;
    if !is_strictly_inside(&canon_plugin_data, &canon_data_root, case_insensitive) {
        return Err(format!("plugin data directory {} escapes {}", canon_plugin_data.display(), canon_data_root.display()));
    }

    let packages_root = base_dir.join("packages");
    let pkg_meta = std::fs::symlink_metadata(&packages_root).map_err(|err| format!("could not inspect {}: {err}", packages_root.display()))?;
    if pkg_meta.file_type().is_symlink() || !pkg_meta.is_dir() {
        return Err(format!("packages root {} must be a plain directory", packages_root.display()));
    }
    let canon_packages_root = std::fs::canonicalize(&packages_root).map(|p| plain_path(&p)).map_err(|err| format!("could not canonicalize {}: {err}", packages_root.display()))?;
    if !is_strictly_inside(&canon_packages_root, &canon_base, case_insensitive) {
        return Err(format!("packages root {} escapes {}", canon_packages_root.display(), canon_base.display()));
    }

    let mut pkg_cursor = packages_root.clone();
    for part in id.split('/') {
        pkg_cursor.push(part);
        let meta = std::fs::symlink_metadata(&pkg_cursor).map_err(|err| format!("could not inspect package folder {}: {err}", pkg_cursor.display()))?;
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Err(format!("plugin package folder {} must be a plain directory", pkg_cursor.display()));
        }
    }
    let canon_plugin_pkg = std::fs::canonicalize(&pkg_cursor).map(|p| plain_path(&p)).map_err(|err| format!("could not canonicalize {}: {err}", pkg_cursor.display()))?;
    if !is_strictly_inside(&canon_plugin_pkg, &canon_packages_root, case_insensitive) {
        return Err(format!("plugin package directory {} escapes {}", canon_plugin_pkg.display(), canon_packages_root.display()));
    }

    Ok((canon_plugin_pkg, canon_plugin_data))
}

fn flag(name: &str, path: &Path) -> OsString {
    let mut text = OsString::from(format!("--{name}="));
    text.push(path.as_os_str());
    text
}

fn push_unique(args: &mut Vec<OsString>, arg: OsString) {
    if !args.contains(&arg) {
        args.push(arg);
    }
}

fn grant(args: &mut Vec<OsString>, name: &str, path: &Path) {
    let plain = plain_path(path);
    push_unique(args, flag(name, &plain));
    if let Some(real) = canonical_variant(&plain) {
        push_unique(args, flag(name, &real));
    }
}

pub fn args_for_plugin(launch: &Launch, id: &str, locale: &str, app_version: &str, dev_root: &Path) -> Result<Vec<OsString>, String> {
    if !valid_id(id) {
        return Err(format!("refusing invalid restricted plugin id {id:?}"));
    }
    let raw_dir = plain_path(&launch.dir);
    if raw_dir.as_os_str().is_empty() || !raw_dir.is_absolute() {
        return Err(format!("refusing non-absolute plugins directory {:?}", launch.dir));
    }
    let dir = canonical_variant(&raw_dir).unwrap_or_else(|| raw_dir.clone());
    let mut args: Vec<OsString> = vec![
        "--disallow-code-generation-from-strings".into(),
        "--max-semi-space-size=2".into(),
        format!("--max-old-space-size={OLD_SPACE_MB}").into(),
        launch.version.permission_flag().into(),
    ];
    if launch.version.has_disable_sigusr1() {
        args.push("--disable-sigusr1".into());
    }
    if launch.files.bundled {
        args.push("--no-experimental-strip-types".into());
    }
    grant(&mut args, "allow-fs-read", &host_root(&launch.files, dev_root));
    grant(&mut args, "allow-fs-read", &raw_dir.join(CONFIG));
    grant(&mut args, "allow-fs-read", &under(&raw_dir.join("packages"), id));
    let data = under(&raw_dir.join("data"), id);
    grant(&mut args, "allow-fs-read", &data);
    grant(&mut args, "allow-fs-write", &data);
    for ancestor in raw_dir.ancestors() {
        push_unique(&mut args, flag("allow-fs-read", &ancestor.join("package.json")));
    }
    if dir != raw_dir {
        for ancestor in dir.ancestors() {
            push_unique(&mut args, flag("allow-fs-read", &ancestor.join("package.json")));
        }
    }
    let script = canonical_variant(&launch.files.script).unwrap_or_else(|| plain_path(&launch.files.script));
    args.extend([
        script.into_os_string(),
        "--dir".into(),
        dir.into_os_string(),
        "--tier".into(),
        "restricted".into(),
        "--plugin".into(),
        id.into(),
        "--peer-rpc".into(),
        "--app-version".into(),
        app_version.into(),
        "--locale".into(),
        locale.into(),
    ]);
    Ok(args)
}

pub fn require_settings_window(label: &str) -> Result<(), UserError> {
    if label == "settings" {
        Ok(())
    } else {
        Err(UserError::new("internal", "Only the settings window can change whether a plugin is trusted.").detail(format!("window={label}")))
    }
}

pub fn trust_failed(id: &str, detail: impl std::fmt::Display) -> UserError {
    UserError::new("pluginsV3.trust", "Fuyu could not change whether this plugin is trusted.").arg("id", id).detail(detail)
}

pub fn trust_confirm_text(locale: &str, id: &str) -> (String, String, String, String) {
    if chinese(locale) {
        (
            "信任这个插件？".to_owned(),
            format!("插件：{id}\n\n浮屿没有审核过它。信任以后它不再受限：浮屿会加载它的界面，它能读写你的文件、运行程序、使用你保存的密钥。\n\n只在你自己要信任它、并且来源可靠时继续。以后可以在插件详情里取消信任。"),
            "信任".to_owned(),
            "取消".to_owned(),
        )
    } else {
        (
            "Trust this plugin?".to_owned(),
            format!("Plugin: {id}\n\nFuyu has not reviewed it. Once trusted it runs without limits: Fuyu loads its interface, and it can read and write your files, run programs and use your saved keys.\n\nContinue only if you chose to trust it and you trust where it came from. You can stop trusting it later in the plugin's details."),
            "Trust".to_owned(),
            "Cancel".to_owned(),
        )
    }
}

pub fn change_trust(file: &Path, id: &str, trusted: bool, confirm: impl FnOnce() -> Result<bool, UserError>) -> Result<bool, UserError> {
    if !valid_id(id) {
        return Err(trust_failed(id, "this is not a plugin id"));
    }
    if trusted {
        let read = std::fs::read_to_string(file).map_err(|error| trust_failed(id, format!("{}: {error}", file.display())))?;
        let text = read.trim_start_matches('\u{feff}');
        let next = builtins_file::set_trusted(text, id, true).map_err(|detail| trust_failed(id, detail))?;
        if next == text {
            return Ok(true);
        }
        if !confirm()? {
            return Ok(false);
        }
    }
    builtins::rewrite(file, |detail| trust_failed(id, detail), |text| builtins_file::set_trusted(text, id, trusted))?;
    Ok(trusted)
}

#[cfg(test)]
#[path = "restricted_tests.rs"]
mod tests;
