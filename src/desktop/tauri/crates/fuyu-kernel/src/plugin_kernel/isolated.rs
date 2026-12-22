use std::{collections::BTreeMap, ffi::OsString};

use plugin_base::patience::StartHistory;

use super::restricted::{plain_path, valid_id, Launch};

const OLD_SPACE_MB: u32 = 192;

pub fn args_for_isolated(launch: &Launch, id: &str, locale: &str, app_version: &str) -> Result<Vec<OsString>, String> {
    if !valid_id(id) {
        return Err(format!("refusing invalid isolated plugin id {id:?}"));
    }
    let dir = plain_path(&launch.dir);
    if dir.as_os_str().is_empty() || !dir.is_absolute() {
        return Err(format!("refusing non-absolute plugins directory {:?}", launch.dir));
    }
    let mut args: Vec<OsString> = vec![
        "--disallow-code-generation-from-strings".into(),
        "--max-semi-space-size=2".into(),
        format!("--max-old-space-size={OLD_SPACE_MB}").into(),
    ];
    if launch.version.has_disable_sigusr1() {
        args.push("--disable-sigusr1".into());
    }
    if launch.version.has_permission_audit() {
        args.push("--permission-audit".into());
    }
    if launch.files.bundled {
        args.push("--no-experimental-strip-types".into());
    }
    args.extend([
        plain_path(&launch.files.script).into_os_string(),
        "--dir".into(),
        dir.into_os_string(),
        "--tier".into(),
        "process".into(),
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

#[derive(Default)]
pub struct StartHistories(BTreeMap<String, (Option<String>, StartHistory)>);

impl StartHistories {
    pub const fn new() -> Self {
        Self(BTreeMap::new())
    }

    pub fn of(&mut self, plugin: &str, version: Option<&str>) -> StartHistory {
        if let Some((known, history)) = self.0.get(plugin) {
            if known.as_deref() == version {
                return history.clone();
            }
        }
        let history = StartHistory::default();
        self.0.insert(plugin.to_owned(), (version.map(str::to_owned), history.clone()));
        history
    }
}

pub const OVERLOADED_KIND: &str = "overloaded";

pub fn classify_down_kind(reason: &str, detail: &str) -> &'static str {
    if plugin_base::overloaded(reason) {
        return OVERLOADED_KIND;
    }
    let combined = format!("{reason}\n{detail}").to_lowercase();
    if combined.contains("did not answer") && combined.contains("heartbeat") {
        "hang"
    } else if combined.contains("out of memory") || combined.contains("allocation failed") {
        "oom"
    } else {
        "crash"
    }
}

#[cfg(test)]
#[path = "isolated_tests.rs"]
mod tests;
