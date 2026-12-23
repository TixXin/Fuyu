use std::{
    fs,
    path::Path,
    sync::{Mutex, MutexGuard, PoisonError},
};

use serde::{Deserialize, Serialize};

use fuyu_base::user_error::UserError;

pub const FILE_NAME: &str = "agent-remote-hosts.json";
const MAX_HOSTS: usize = 8;
const MAX_CUSTOM: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomHost {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    pub host: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct RemoteHostsFile {
    hosts: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    custom: Vec<CustomHost>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshTarget {
    pub destination: String,
    pub port: Option<u16>,
}

pub fn is_valid_alias(alias: &str) -> bool {
    (1..=64).contains(&alias.len())
        && !alias.starts_with('-')
        && !alias.chars().all(|c| c == '.')
        && alias.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '@'))
}

fn is_valid_host_name(host: &str) -> bool {
    (1..=253).contains(&host.len())
        && !host.starts_with('-')
        && host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ':'))
}

fn is_valid_user(user: &str) -> bool {
    (1..=32).contains(&user.len())
        && !user.starts_with('-')
        && user.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn read_file(app_dir: &Path) -> RemoteHostsFile {
    load(app_dir).unwrap_or_default()
}

fn load(app_dir: &Path) -> Result<RemoteHostsFile, UserError> {
    let unreadable = || UserError::new("remoteHosts.unreadable", "Could not read the saved remote computers; they are kept as they are.");
    let text = fuyu_base::fs_write::read_if_there(&app_dir.join(FILE_NAME)).map_err(|error| unreadable().detail(error))?.unwrap_or_default();
    let text = text.trim_start_matches('\u{feff}').trim();
    if text.is_empty() {
        return Ok(RemoteHostsFile::default());
    }
    let mut file = serde_json::from_str::<RemoteHostsFile>(text).map_err(|error| unreadable().detail(error))?;
    file.hosts.retain(|host| is_valid_alias(host));
    file.hosts.truncate(MAX_HOSTS);
    file.custom.retain(|custom| check(custom).is_ok());
    file.custom.truncate(MAX_CUSTOM);
    Ok(file)
}

fn lock() -> MutexGuard<'static, ()> {
    static CHANGING: Mutex<()> = Mutex::new(());
    CHANGING.lock().unwrap_or_else(PoisonError::into_inner)
}

fn save(app_dir: &Path, file: &RemoteHostsFile) -> Result<(), UserError> {
    let text = serde_json::to_string_pretty(file)
        .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?;
    fs::create_dir_all(app_dir).map_err(|error| {
        UserError::new("file.create", format!("Could not create {}.", app_dir.display()))
            .arg("path", app_dir.display().to_string())
            .detail(error)
    })?;
    fuyu_base::fs_write::replace_file_durably(&app_dir.join(FILE_NAME), text.as_bytes())
        .map_err(|error| UserError::new("remoteHosts.save", "Could not save the remote computers.").detail(error))
}

pub fn read(app_dir: &Path) -> Vec<String> {
    read_file(app_dir).hosts
}

pub fn custom(app_dir: &Path) -> Vec<CustomHost> {
    read_file(app_dir).custom
}

pub fn chosen_targets(app_dir: &Path) -> Vec<(String, SshTarget)> {
    let file = read_file(app_dir);
    file.hosts.iter().map(|name| (name.clone(), target_in(&file.custom, name))).collect()
}

pub fn target(app_dir: &Path, name: &str) -> SshTarget {
    target_in(&read_file(app_dir).custom, name)
}

fn target_in(custom: &[CustomHost], name: &str) -> SshTarget {
    match custom.iter().find(|custom| custom.name == name) {
        Some(custom) => SshTarget {
            destination: match &custom.user {
                Some(user) => format!("{user}@{}", custom.host),
                None => custom.host.clone(),
            },
            port: custom.port,
        },
        None => SshTarget { destination: name.to_string(), port: None },
    }
}

pub fn write(app_dir: &Path, hosts: &[String]) -> Result<Vec<String>, UserError> {
    let mut chosen: Vec<String> = Vec::new();
    for host in hosts.iter().map(|host| host.trim()) {
        if !is_valid_alias(host) {
            return Err(UserError::new("remoteHosts.host", format!("\"{host}\" is not an SSH host name.")).arg("host", host));
        }
        if !chosen.iter().any(|known| known == host) {
            chosen.push(host.to_string());
        }
    }
    if chosen.len() > MAX_HOSTS {
        return Err(UserError::new("remoteHosts.tooMany", format!("At most {MAX_HOSTS} computers.")).arg("max", MAX_HOSTS));
    }
    let _changing = lock();
    let custom = load(app_dir)?.custom;
    save(app_dir, &RemoteHostsFile { hosts: chosen.clone(), custom })?;
    Ok(chosen)
}

fn check(custom: &CustomHost) -> Result<CustomHost, UserError> {
    let host = custom.host.trim().to_string();
    if !is_valid_host_name(&host) {
        return Err(UserError::new("remoteHosts.address", format!("\"{host}\" is not a host name or address.")).arg("host", host.as_str()));
    }
    let name = match custom.name.trim() {
        "" => host.clone(),
        name => name.to_string(),
    };
    if !is_valid_alias(&name) {
        return Err(UserError::new(
            "remoteHosts.name",
            format!("\"{name}\" cannot be a name: use letters, digits, . _ - or @."),
        )
        .arg("name", name.as_str()));
    }
    let user = custom.user.as_deref().map(str::trim).filter(|user| !user.is_empty());
    if let Some(user) = user.filter(|user| !is_valid_user(user)) {
        return Err(UserError::new("remoteHosts.user", format!("\"{user}\" is not a user name.")).arg("user", user));
    }
    if custom.port == Some(0) {
        return Err(UserError::new("remoteHosts.port", "The port must be 1–65535."));
    }
    Ok(CustomHost { name, user: user.map(str::to_string), host, port: custom.port })
}

pub fn add_custom(app_dir: &Path, custom: &CustomHost) -> Result<Vec<CustomHost>, UserError> {
    let custom = check(custom)?;
    let _changing = lock();
    let mut file = load(app_dir)?;
    match file.custom.iter().position(|known| known.name == custom.name) {
        Some(index) => file.custom[index] = custom.clone(),
        None if file.custom.len() >= MAX_CUSTOM => {
            return Err(UserError::new("remoteHosts.tooManyCustom", format!("At most {MAX_CUSTOM} added computers.")).arg("max", MAX_CUSTOM));
        }
        None => file.custom.push(custom.clone()),
    }
    if !file.hosts.contains(&custom.name) && file.hosts.len() < MAX_HOSTS {
        file.hosts.push(custom.name);
    }
    save(app_dir, &file)?;
    Ok(file.custom)
}

pub fn remove_custom(app_dir: &Path, name: &str) -> Result<Vec<CustomHost>, UserError> {
    let _changing = lock();
    let mut file = load(app_dir)?;
    file.custom.retain(|custom| custom.name != name);
    file.hosts.retain(|host| host != name);
    save(app_dir, &file)?;
    Ok(file.custom)
}

pub fn ssh_config_hosts(config: &str) -> Vec<String> {
    let mut hosts: Vec<String> = Vec::new();
    for line in config.lines() {
        let line = line.trim();
        let Some((keyword, rest)) = line.split_once(|c: char| c.is_whitespace() || c == '=') else {
            continue;
        };
        if !keyword.eq_ignore_ascii_case("host") {
            continue;
        }
        for alias in rest.split_whitespace().map(|alias| alias.trim_matches('"')) {
            if is_valid_alias(alias) && !hosts.iter().any(|known| known == alias) {
                hosts.push(alias.to_string());
            }
        }
    }
    hosts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("fuyu-remote-hosts-{tag}-{}", std::process::id()))
    }

    fn cleanup(dir: &Path) {
        let _ = fs::remove_file(dir.join(FILE_NAME));
        let _ = fs::remove_dir(dir);
    }

    #[test]
    fn lists_host_aliases_without_patterns_or_repeats() {
        let config = "Host zcm6 zcm6-proxy\n  HostName ln2\n\nHost zcm6\nHost *\nhost=nc-e\nHost !bad *.x dghpc\nMatch host foo\n";
        assert_eq!(ssh_config_hosts(config), ["zcm6", "zcm6-proxy", "nc-e", "dghpc"]);
    }

    #[test]
    fn aliases_that_ssh_could_read_as_options_are_refused() {
        assert!(is_valid_alias("zcm6-gateway"));
        assert!(is_valid_alias("user@host.example"));
        assert!(!is_valid_alias("-oProxyCommand=calc"));
        assert!(!is_valid_alias("a b"));
        assert!(!is_valid_alias(""));
        for folder_like in [".", "..", "..."] {
            assert!(!is_valid_alias(folder_like), "{folder_like} would point the mirror and ssh config outside their folders");
        }
    }

    #[test]
    fn saving_drops_repeats_and_refuses_bad_names() {
        let dir = temp_dir("write");
        assert_eq!(write(&dir, &["zcm6".into(), " zcm6 ".into(), "nc-e".into()]).unwrap(), ["zcm6", "nc-e"]);
        assert_eq!(read(&dir), ["zcm6", "nc-e"]);
        assert_eq!(write(&dir, &["-x".into()]).unwrap_err().code(), "remoteHosts.host");
        cleanup(&dir);
    }

    #[test]
    fn added_computers_are_switched_on_reached_by_address_and_kept_when_choosing() {
        let dir = temp_dir("custom");
        write(&dir, &["zcm6".into()]).unwrap();
        let lab = CustomHost { name: " lab ".into(), user: Some("louis".into()), host: "10.0.0.5".into(), port: Some(2222) };
        assert_eq!(add_custom(&dir, &lab).unwrap()[0].name, "lab");
        let bare = CustomHost { name: String::new(), user: None, host: "gpu.example.org".into(), port: None };
        add_custom(&dir, &bare).unwrap();
        assert_eq!(
            chosen_targets(&dir),
            [
                ("zcm6".into(), SshTarget { destination: "zcm6".into(), port: None }),
                ("lab".into(), SshTarget { destination: "louis@10.0.0.5".into(), port: Some(2222) }),
                ("gpu.example.org".into(), SshTarget { destination: "gpu.example.org".into(), port: None }),
            ]
        );
        write(&dir, &["zcm6".into()]).unwrap();
        assert_eq!(custom(&dir).len(), 2);
        assert_eq!(remove_custom(&dir, "lab").unwrap().len(), 1);
        cleanup(&dir);
    }

    #[test]
    fn added_computers_that_ssh_could_misread_are_refused() {
        let dir = temp_dir("refuse");
        let with = |user: Option<&str>, host: &str, port| CustomHost { name: String::new(), user: user.map(Into::into), host: host.into(), port };
        assert_eq!(add_custom(&dir, &with(None, "-oProxyCommand=calc", None)).unwrap_err().code(), "remoteHosts.address");
        assert_eq!(add_custom(&dir, &with(Some("-l"), "host", None)).unwrap_err().code(), "remoteHosts.user");
        assert_eq!(add_custom(&dir, &with(None, "a b", None)).unwrap_err().code(), "remoteHosts.address");
        assert_eq!(add_custom(&dir, &with(None, "host", Some(0))).unwrap_err().code(), "remoteHosts.port");
        assert_eq!(add_custom(&dir, &with(None, "fe80::1", None)).unwrap_err().code(), "remoteHosts.name");
        cleanup(&dir);
    }

    #[test]
    fn computers_added_removed_and_chosen_at_the_same_time_are_all_kept() {
        for round in 0..10 {
            let dir = temp_dir("together");
            cleanup(&dir);
            let named = |name: String| CustomHost { name, user: None, host: "10.0.0.5".into(), port: None };
            add_custom(&dir, &named("gone".into())).unwrap();
            let together = std::sync::Barrier::new(6);
            std::thread::scope(|scope| {
                for n in 0..4 {
                    let (dir, together) = (&dir, &together);
                    scope.spawn(move || {
                        together.wait();
                        add_custom(dir, &named(format!("lab{n}"))).unwrap();
                    });
                }
                scope.spawn(|| {
                    together.wait();
                    write(&dir, &["zcm6".into()]).unwrap();
                });
                together.wait();
                remove_custom(&dir, "gone").unwrap();
            });
            let mut names: Vec<String> = custom(&dir).into_iter().map(|custom| custom.name).collect();
            names.sort();
            assert_eq!(names, ["lab0", "lab1", "lab2", "lab3"], "round {round}");
            cleanup(&dir);
        }
    }

    #[test]
    fn a_list_that_cannot_be_read_is_never_replaced() {
        let dir = temp_dir("unreadable");
        cleanup(&dir);
        fs::create_dir_all(&dir).unwrap();
        let lab = CustomHost { name: "lab".into(), user: None, host: "10.0.0.5".into(), port: None };
        for damaged in [r#"{ "hosts": ["zcm6"], "cus"#, r#"{ "hosts": 1 }"#] {
            fs::write(dir.join(FILE_NAME), damaged).unwrap();
            for error in [write(&dir, &["a6".into()]).unwrap_err(), add_custom(&dir, &lab).unwrap_err(), remove_custom(&dir, "lab").unwrap_err()] {
                assert_eq!(error.code(), "remoteHosts.unreadable");
            }
            assert_eq!(fs::read_to_string(dir.join(FILE_NAME)).unwrap(), damaged);
            assert!(read(&dir).is_empty());
        }
        fs::write(dir.join(FILE_NAME), "\u{feff}{ \"hosts\": [\"zcm6\"] }").unwrap();
        add_custom(&dir, &lab).unwrap();
        assert_eq!(read(&dir), ["zcm6", "lab"]);
        fs::write(dir.join(FILE_NAME), "").unwrap();
        assert_eq!(write(&dir, &["a6".into()]).unwrap(), ["a6"]);
        cleanup(&dir);
    }

    #[test]
    fn files_from_before_added_computers_still_read() {
        let dir = temp_dir("old");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(FILE_NAME), r#"{ "hosts": ["zcm6"] }"#).unwrap();
        assert_eq!(read(&dir), ["zcm6"]);
        assert!(custom(&dir).is_empty());
        cleanup(&dir);
    }
}
