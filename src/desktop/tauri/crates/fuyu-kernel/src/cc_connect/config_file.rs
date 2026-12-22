use super::agents;
use fuyu_base::user_error::UserError;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

pub const FILE_NAME: &str = "config.toml";
pub const PLATFORMS: [&str; 3] = ["telegram", "discord", "feishu"];

pub struct NewProject<'a> {
    pub name: &'a str,
    pub agent: &'a str,
    pub work_dir: &'a str,
    pub platform: &'a str,
    pub token: &'a str,
    pub allow_from: &'a str,
    pub proxy: Option<&'a str>,
}

pub fn config_path(data_dir: &Path) -> PathBuf {
    data_dir.join(FILE_NAME)
}

fn id_like(value: &str) -> bool {
    (1..=64).contains(&value.len()) && value.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

pub fn check(project: &NewProject, taken: &[String]) -> Result<(), UserError> {
    let dir = Path::new(project.work_dir);
    if !dir.is_absolute() || !dir.is_dir() {
        return Err(work_dir_missing(project.work_dir));
    }
    check_fields(project, taken)
}

pub fn work_dir_missing(work_dir: &str) -> UserError {
    UserError::new("ccConnect.workDir", format!("The work folder does not exist: {work_dir}")).arg("path", work_dir)
}

pub fn check_fields(project: &NewProject, taken: &[String]) -> Result<(), UserError> {
    if !id_like(project.name) {
        return Err(UserError::new("ccConnect.projectName", "A project name takes letters, digits, - and _, up to 64 characters."));
    }
    if taken.iter().any(|name| name == project.name) {
        return Err(UserError::new("ccConnect.projectTaken", format!("cc-connect already has a project called {}; pick another name.", project.name)).arg("name", project.name));
    }
    if agents::find(project.agent).is_none() {
        return Err(UserError::new("ccConnect.agent", format!("Unsupported agent: {}", project.agent)).arg("agent", project.agent));
    }
    if !PLATFORMS.contains(&project.platform) {
        return Err(UserError::new("ccConnect.platform", format!("Unsupported platform: {}", project.platform)).arg("platform", project.platform));
    }
    if project.platform == "feishu" {
        return Ok(());
    }
    if project.token.is_empty() || project.token.len() > 512 || project.token.chars().any(|ch| ch.is_whitespace() || ch.is_control()) {
        return Err(UserError::new("ccConnect.token", "That bot token does not look right."));
    }
    let ids: Vec<&str> = project.allow_from.split(',').map(str::trim).collect();
    if ids.iter().any(|id| !id_like(id)) {
        return Err(UserError::new("ccConnect.allowFrom", "Fill in your own user ID (several separated by commas), or anyone who finds the bot can use this computer."));
    }
    Ok(())
}

pub fn toml_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if ch.is_control() => out.push_str(&format!("\\u{:04X}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

pub fn project_block(project: &NewProject, today: &str) -> String {
    let mode = agents::find(project.agent).and_then(|agent| agent.mode).map(|mode| format!("mode = {}\n", toml_string(mode))).unwrap_or_default();
    let mut block = format!(
        "\n# Added by Fuyu on {today}.\n[[projects]]\nname = {}\n\n[projects.agent]\ntype = {}\n\n\
         [projects.agent.options]\nwork_dir = {}\n{mode}\n[[projects.platforms]]\ntype = {}\n\n[projects.platforms.options]\n",
        toml_string(project.name),
        toml_string(project.agent),
        toml_string(project.work_dir),
        toml_string(project.platform),
    );
    if project.platform != "feishu" {
        block.push_str(&format!("token = {}\nallow_from = {}\n", toml_string(project.token), toml_string(project.allow_from)));
        if let Some(proxy) = project.proxy {
            block.push_str(&format!("proxy = {}\n", toml_string(proxy)));
        }
    }
    block
}

fn trimmed_lines(text: &str) -> impl Iterator<Item = &str> {
    text.trim_start_matches('\u{feff}').lines().map(str::trim)
}

pub fn project_names(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut in_project = false;
    for line in trimmed_lines(text) {
        if line.starts_with('[') {
            in_project = line == "[[projects]]";
            continue;
        }
        if !in_project {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        if key.trim() == "name" {
            let value = value.split('#').next().unwrap_or("").trim().trim_matches(|ch| ch == '"' || ch == '\'');
            names.push(value.to_string());
            in_project = false;
        }
    }
    names
}

pub fn project_agents(text: &str) -> BTreeMap<String, String> {
    let mut agents = BTreeMap::new();
    let mut section = "";
    let mut project: Option<String> = None;
    for line in trimmed_lines(text) {
        if line.starts_with('[') {
            section = line;
            if line == "[[projects]]" {
                project = None;
            }
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let value = value.split('#').next().unwrap_or("").trim().trim_matches(|ch| ch == '"' || ch == '\'').to_string();
        match (section, key.trim()) {
            ("[[projects]]", "name") if project.is_none() => project = Some(value),
            ("[projects.agent]", "type") => {
                if let Some(name) = &project {
                    agents.insert(name.clone(), value);
                }
            }
            _ => {}
        }
    }
    agents
}

pub fn add_project(path: &Path, project: &NewProject, today: &str, stamp: &str) -> Result<Option<String>, UserError> {
    let original = match fs::read_to_string(path) {
        Ok(text) => Some(text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(UserError::new("file.read", format!("Could not read {}.", path.display())).arg("path", path.display().to_string()).detail(error)),
    };
    check(project, &original.as_deref().map(project_names).unwrap_or_default())?;
    let mut text = match &original {
        Some(text) => {
            let backup = path.with_file_name(format!("{BACKUP_PREFIX}{stamp}"));
            fuyu_base::private_files::write(&backup, text.as_bytes())
                .map_err(|error| UserError::new("file.backup", format!("Could not back up {}.", path.display())).arg("path", path.display().to_string()).detail(error))?;
            prune_backups(path);
            text.trim_end().to_string()
        }
        None => "# cc-connect configuration, started by Fuyu. `cc-connect config example` prints every option.".to_string(),
    };
    text.push('\n');
    text.push_str(&project_block(project, today));
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|error| UserError::new("file.create", format!("Could not create {}.", dir.display())).arg("path", dir.display().to_string()).detail(error))?;
        let _ = fuyu_base::private_files::tighten(dir);
    }
    write(path, &text)?;
    Ok(original)
}

pub fn restore(path: &Path, original: Option<&str>) -> Result<(), UserError> {
    match original {
        Some(text) => write(path, text),
        None => fs::remove_file(path).map_err(|error| UserError::new("file.undo", format!("Could not undo {}.", path.display())).arg("path", path.display().to_string()).detail(error)),
    }
}

const BACKUP_PREFIX: &str = "config.toml.bak-fuyu-";
const BACKUPS_KEPT: usize = 2;

fn prune_backups(path: &Path) {
    let Some(dir) = path.parent() else { return };
    let Ok(entries) = fs::read_dir(dir) else { return };
    let mut backups: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|file| file.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.starts_with(BACKUP_PREFIX)))
        .collect();
    backups.sort();
    let extra = backups.len().saturating_sub(BACKUPS_KEPT);
    for old in &backups[..extra] {
        let _ = fs::remove_file(old);
    }
}

fn write(path: &Path, text: &str) -> Result<(), UserError> {
    let temp = path.with_file_name(format!("{FILE_NAME}.fuyu.tmp"));
    fuyu_base::private_files::write(&temp, text.as_bytes()).map_err(|error| UserError::new("file.write", format!("Could not write {}.", temp.display())).arg("path", temp.display().to_string()).detail(error))?;
    fs::rename(&temp, path).map_err(|error| UserError::new("file.write", format!("Could not write {}.", path.display())).arg("path", path.display().to_string()).detail(error))
}

#[cfg(test)]
mod tests {
    use super::{add_project, check, check_fields, project_agents, project_block, project_names, restore, toml_string, NewProject};
    use std::fs;

    fn telegram<'a>(name: &'a str, work_dir: &'a str, allow_from: &'a str) -> NewProject<'a> {
        NewProject { name, agent: "claudecode", work_dir, platform: "telegram", token: "123:abc", allow_from, proxy: Some("http://127.0.0.1:7897") }
    }

    #[test]
    fn strings_are_escaped_for_toml() {
        assert_eq!(toml_string(r"C:\Users\a"), r#""C:\\Users\\a""#);
        assert_eq!(toml_string("a\"b\nc\u{1}"), r#""a\"b\nc\u0001""#);
    }

    #[test]
    fn a_project_needs_a_free_plain_name_a_folder_and_who_may_use_it() {
        let home = std::env::temp_dir();
        let home = home.to_str().unwrap();
        assert!(check(&telegram("phone", home, "123456"), &[]).is_ok());
        assert!(check(&telegram("phone", home, "123,456"), &[]).is_ok());
        assert_eq!(check(&telegram("phone", home, "123"), &["phone".into()]).unwrap_err().code(), "ccConnect.projectTaken");
        assert!(check(&telegram("my phone", home, "123"), &[]).is_err());
        assert!(check(&telegram("phone", r"Z:\nowhere\at\all", "123"), &[]).is_err());
        for open in ["", "*", "123,*", "1 2"] {
            assert!(check(&telegram("phone", home, open), &[]).is_err(), "{open:?}");
        }
        let feishu = NewProject { platform: "feishu", token: "", allow_from: "", ..telegram("phone", home, "") };
        assert!(check(&feishu, &[]).is_ok());
        assert!(check(&NewProject { agent: "codex", ..telegram("phone", home, "1") }, &[]).is_ok());
        assert_eq!(check(&NewProject { agent: "gemini", ..telegram("phone", home, "1") }, &[]).unwrap_err().code(), "ccConnect.agent");
        assert!(check(&NewProject { agent: "qoder", ..telegram("phone", home, "1") }, &[]).is_ok());
        assert!(check_fields(&telegram("phone", "/not/here/at/all", "1"), &[]).is_ok());
        assert_eq!(check(&telegram("phone", "/not/here/at/all", "1"), &[]).unwrap_err().code(), "ccConnect.workDir");
    }

    #[test]
    fn the_block_is_a_claude_code_project_with_one_platform() {
        let block = project_block(&telegram("phone", r"C:\work", "123"), "2026-11-09");
        assert!(block.contains("[[projects]]\nname = \"phone\""));
        assert!(block.contains("type = \"claudecode\""));
        assert!(block.contains(r#"work_dir = "C:\\work""#));
        assert!(block.contains("type = \"telegram\""));
        assert!(block.contains("token = \"123:abc\"\nallow_from = \"123\"\nproxy = \"http://127.0.0.1:7897\""));
        let feishu = NewProject { platform: "feishu", token: "", allow_from: "", proxy: None, ..telegram("phone", r"C:\work", "") };
        assert!(project_block(&feishu, "2026-11-09").ends_with("[projects.platforms.options]\n"));
        let codex = project_block(&NewProject { agent: "codex", ..telegram("phone", r"C:\work", "123") }, "2026-11-09");
        assert!(codex.contains("[projects.agent]\ntype = \"codex\"") && codex.contains("mode = \"suggest\""));
        let kimi = project_block(&NewProject { agent: "kimi", ..telegram("phone", "/w", "123") }, "2026-11-15");
        assert!(kimi.contains("work_dir = \"/w\"\n\n[[projects.platforms]]") && !kimi.contains("mode ="));
    }

    #[test]
    fn each_project_has_the_agent_type_under_it() {
        let text = "[[projects]]\nname = \"pc\"\n[projects.agent]\ntype = \"claudecode\" # main\n[projects.agent.options]\ntype = \"no\"\n\
                    [[projects.platforms]]\ntype = \"telegram\"\n[[projects]]\nname = 'cx'\n[projects.agent]\ntype='codex'\n[[projects]]\nname = \"bare\"\n";
        let agents = project_agents(text);
        assert_eq!(agents.get("pc").map(String::as_str), Some("claudecode"));
        assert_eq!(agents.get("cx").map(String::as_str), Some("codex"));
        assert_eq!(agents.get("bare"), None);
    }

    #[test]
    fn project_names_are_the_first_name_under_each_project() {
        let text = "[log]\nname = \"no\"\n[[projects]]\nname = \"a\" # mine\n[projects.agent]\nname = \"x\"\n[[projects]]\n  name='b'\n";
        assert_eq!(project_names(text), ["a", "b"]);
        let saved_by_notepad = "\u{feff}[[projects]]\r\nname = \"pc\"\r\n[projects.agent]\r\ntype = \"codex\"\r\n";
        assert_eq!(project_names(saved_by_notepad), ["pc"]);
        assert_eq!(project_agents(saved_by_notepad).get("pc").map(String::as_str), Some("codex"));
    }

    #[test]
    fn adding_keeps_the_old_text_backs_it_up_and_can_be_undone() {
        let dir = std::env::temp_dir().join(format!("fuyu-cc-connect-config-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("config.toml");
        let work = std::env::temp_dir();
        let work = work.to_str().unwrap();

        let none = add_project(&path, &telegram("a", work, "1"), "2026-11-09", "1").unwrap();
        assert_eq!(none, None);
        let first = fs::read_to_string(&path).unwrap();
        assert_eq!(project_names(&first), ["a"]);

        let had = add_project(&path, &telegram("b", work, "1"), "2026-11-09", "2").unwrap();
        assert_eq!(had.as_deref(), Some(first.as_str()));
        assert_eq!(fs::read_to_string(dir.join("config.toml.bak-fuyu-2")).unwrap(), first);
        let both = fs::read_to_string(&path).unwrap();
        assert!(both.starts_with(first.trim_end()));
        assert_eq!(project_names(&both), ["a", "b"]);
        assert!(add_project(&path, &telegram("b", work, "1"), "2026-11-09", "3").is_err());

        fs::write(dir.join("config.toml.bak"), "mine").unwrap();
        for (name, stamp) in [("c", "4"), ("d", "5"), ("e", "6"), ("f", "7")] {
            add_project(&path, &telegram(name, work, "1"), "2026-11-09", stamp).unwrap();
        }
        let mut kept: Vec<String> = fs::read_dir(&dir).unwrap().flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
        kept.sort();
        assert_eq!(kept, ["config.toml", "config.toml.bak", "config.toml.bak-fuyu-6", "config.toml.bak-fuyu-7"]);
        assert_eq!(fs::read_to_string(dir.join("config.toml.bak")).unwrap(), "mine");
        assert_eq!(project_names(&fs::read_to_string(dir.join("config.toml.bak-fuyu-7")).unwrap()), ["a", "b", "c", "d", "e"]);

        restore(&path, had.as_deref()).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), first);
        restore(&path, None).unwrap();
        assert!(!path.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_the_newest_backups_stay_and_on_unix_only_the_owner_reads_them() {
        let dir = std::env::temp_dir().join(format!("fuyu-cc-connect-private-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("config.toml");
        let work = std::env::temp_dir();
        for (index, stamp) in ["20261101-000000", "20261102-000000", "20261103-000000", "20261104-000000"].iter().enumerate() {
            add_project(&path, &telegram(&format!("p{index}"), work.to_str().unwrap(), "1"), "2026-11-09", stamp).unwrap();
        }
        let mut left: Vec<String> = fs::read_dir(&dir).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, ["config.toml", "config.toml.bak-fuyu-20261103-000000", "config.toml.bak-fuyu-20261104-000000"]);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |name: &str| fs::metadata(dir.join(name)).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode("config.toml"), 0o600, "the file holds bot tokens");
            assert_eq!(mode("config.toml.bak-fuyu-20261104-000000"), 0o600);
            assert_eq!(fs::metadata(&dir).unwrap().permissions().mode() & 0o077, 0);
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
