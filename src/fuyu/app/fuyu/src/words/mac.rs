use std::process::Command;

pub fn speaks_chinese() -> bool {
    let said = Command::new("/usr/bin/defaults").args(["read", "-g", "AppleLanguages"]).output();
    said.is_ok_and(|said| {
        let languages = String::from_utf8_lossy(&said.stdout).into_owned();
        languages.lines().map(|line| line.trim().trim_matches(['"', ','])).find(|line| !line.is_empty() && *line != "(").is_some_and(|first| first.starts_with("zh"))
    })
}
