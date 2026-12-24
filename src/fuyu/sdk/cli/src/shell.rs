use std::process::Command;

#[cfg(windows)]
pub fn running(command: &str) -> Option<Command> {
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut process = match win::bash() {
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
    let mut process = Command::new("/bin/sh");
    process.arg("-c").arg(command);
    Some(process)
}

#[cfg(windows)]
mod win {
    use std::path::PathBuf;

    pub fn bash() -> Option<PathBuf> {
        let absolute = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|path| path.is_absolute());
        let mut candidates: Vec<PathBuf> = absolute("CLAUDE_CODE_GIT_BASH_PATH").into_iter().collect();
        if let Some(root) = absolute("EXEPATH") {
            candidates.push(root.join("bin").join("bash.exe"));
            candidates.push(root.join("bash.exe"));
        }
        if let Some(git) = git() {
            candidates.extend(git.ancestors().skip(1).take(4).map(|dir| dir.join("bin").join("bash.exe")));
        }
        candidates.into_iter().find(|path| path.is_file())
    }

    fn git() -> Option<PathBuf> {
        std::env::split_paths(&std::env::var_os("PATH")?)
            .filter(|dir| dir.is_absolute())
            .map(|dir| dir.join("git.exe"))
            .find(|path| path.is_file())
    }
}
