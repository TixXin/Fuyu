use std::process::{Child, Command};

#[cfg(windows)]
pub struct Family(Option<fuyu_relay::Tree>);

#[cfg(windows)]
impl Family {
    pub fn of(child: &Child) -> Self {
        Self(fuyu_relay::Tree::of(child))
    }

    pub fn end(&self, child: &mut Child) {
        if let Some(tree) = &self.0 {
            tree.end();
        }
        child.kill().ok();
    }
}

#[cfg(not(windows))]
pub struct Family;

#[cfg(not(windows))]
impl Family {
    pub fn of(_child: &Child) -> Self {
        Self
    }

    pub fn end(&self, child: &mut Child) {
        let group = format!("-{}", child.id());
        Command::new("/bin/kill").args(["-9", "--", &group]).status().ok();
        child.kill().ok();
    }
}

#[cfg(windows)]
pub fn running(command: &str) -> Option<Command> {
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut process = match fuyu_relay::git_bash() {
        Some(bash) => {
            let mut process = Command::new(bash);
            process.raw_arg(r#"-c "eval \"$FUYU_STATUSLINE_NEXT\"""#);
            process
        }
        None => {
            let system = fuyu_relay::system_directory()?;
            let mut process = Command::new(std::path::Path::new(&system).join("cmd.exe"));
            process.raw_arg(r#"/d /s /c "%FUYU_STATUSLINE_NEXT%""#);
            process
        }
    };
    process.env("FUYU_STATUSLINE_NEXT", command).creation_flags(CREATE_NO_WINDOW);
    Some(process)
}

#[cfg(not(windows))]
pub fn running(command: &str) -> Option<Command> {
    use std::os::unix::process::CommandExt;

    let mut process = Command::new("/bin/sh");
    process.arg("-c").arg(command).process_group(0);
    Some(process)
}

#[cfg(all(test, not(windows)))]
mod tests {
    use std::io::Write;
    use std::process::Stdio;

    use super::running;

    #[test]
    fn runs_a_chained_command_with_stdin_and_unicode_paths() {
        let dir = std::env::temp_dir().join(format!("fuyu shell 中文 {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("say it.txt");
        std::fs::write(&file, "from-file").unwrap();
        let quoted = format!("'{}'", file.to_string_lossy().replace('\'', "'\\''"));
        let mut child = running(&format!("cat; printf ':'; cat {quoted}"))
            .unwrap()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(b"from-stdin").unwrap();
        let output = child.wait_with_output().unwrap();
        std::fs::remove_dir_all(&dir).ok();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(String::from_utf8(output.stdout).unwrap(), "from-stdin:from-file");
    }
}
