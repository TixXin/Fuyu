use std::process::Command;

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
    let mut process = Command::new("/bin/sh");
    process.arg("-c").arg(command);
    Some(process)
}
