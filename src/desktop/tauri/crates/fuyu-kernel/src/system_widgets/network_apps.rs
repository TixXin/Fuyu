use std::{collections::BTreeSet, fs, path::PathBuf};

use serde::{Deserialize, Serialize};

pub const FILE_NAME: &str = "quick-launch-network.json";
const VERSION: u32 = 1;

#[derive(Debug, Deserialize, Serialize)]
struct StoredFile {
    version: u32,
    paths: BTreeSet<String>,
}

pub struct NetworkApps {
    file: PathBuf,
}

impl NetworkApps {
    pub fn at(file: PathBuf) -> Self {
        Self { file }
    }

    fn paths(&self) -> BTreeSet<String> {
        fs::read_to_string(&self.file)
            .ok()
            .and_then(|raw| serde_json::from_str::<StoredFile>(&raw).ok())
            .filter(|stored| stored.version == VERSION)
            .map(|stored| stored.paths)
            .unwrap_or_default()
    }

    pub fn allowed(&self, path: &str) -> bool {
        self.paths().contains(&path.to_lowercase())
    }

    pub fn allow(&self, path: &str) -> Result<(), String> {
        let mut paths = self.paths();
        if !paths.insert(path.to_lowercase()) {
            return Ok(());
        }
        let body = serde_json::to_vec_pretty(&StoredFile { version: VERSION, paths }).map_err(|error| error.to_string())?;
        fuyu_base::fs_write::replace_file(&self.file, &body).map_err(|error| format!("Could not write {}: {error}", self.file.display()))
    }
}

pub struct Question {
    pub title: &'static str,
    pub body: String,
    pub open: &'static str,
    pub cancel: &'static str,
}

fn printable(path: &str) -> String {
    let hidden = |ch: char| ch.is_control() || matches!(ch, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
    path.chars().filter(|ch| !hidden(*ch)).collect()
}

pub fn question(chinese: bool, path: &str) -> Question {
    let path = printable(path);
    if chinese {
        Question {
            title: "打开网络共享里的程序",
            body: format!("这个程序不在这台电脑上，而是在网络共享里：\n\n{path}\n\n能改那个共享文件夹的人也能换掉它。只在你信任这个位置时打开。允许后，以后打开它不再询问。"),
            open: "打开",
            cancel: "取消",
        }
    } else {
        Question {
            title: "Open a program from a network share",
            body: format!("This program is not on this computer but on a network share:\n\n{path}\n\nAnyone who can change that shared folder can replace it. Open it only if you trust that place. Once you allow it, it opens without asking."),
            open: "Open",
            cancel: "Cancel",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{question, NetworkApps, FILE_NAME};

    #[test]
    fn an_allowed_program_is_remembered_and_only_that_one() {
        let dir = std::env::temp_dir().join(format!("fuyu-network-apps-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let apps = NetworkApps::at(dir.join(FILE_NAME));
        let tool = r"\\server\share\Tool.exe";
        assert!(!apps.allowed(tool));
        apps.allow(tool).unwrap();
        let later = NetworkApps::at(dir.join(FILE_NAME));
        assert!(later.allowed(tool) && later.allowed(&tool.to_uppercase()));
        assert!(!later.allowed(r"\\server\share\Other.exe"));
        std::fs::write(dir.join(FILE_NAME), "not json").unwrap();
        assert!(!later.allowed(tool), "a broken file asks again");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_question_names_the_program_in_both_languages() {
        for chinese in [true, false] {
            assert!(question(chinese, r"\\server\share\Tool.exe").body.contains(r"\\server\share\Tool.exe"));
            let plain = question(chinese, "").body.lines().count();
            let body = question(chinese, "//server/a\r\nb\u{2028}\u{202e}\tc.app").body;
            assert!(body.contains("//server/abc.app") && body.lines().count() == plain, "a path cannot add lines of its own: {body}");
        }
    }
}
