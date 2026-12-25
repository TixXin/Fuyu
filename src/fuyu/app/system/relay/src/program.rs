use std::{
    fs, io,
    path::{Path, PathBuf},
};

use fuyu_relay::{bash_hook, git_bash, plain_hook, system_directory};
use fuyu_system_base::Failure;
use fuyu_system_relay::HookCommand;

pub fn path(home: &Path) -> PathBuf {
    home.join("bin").join(if cfg!(windows) { "fuyu.exe" } else { "fuyu" })
}

pub fn shown(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

pub fn place(from: &Path, to: &Path) -> io::Result<()> {
    let bytes = fs::read(from)?;
    if fs::read(to).is_ok_and(|there| there == bytes) {
        #[cfg(target_os = "macos")]
        crate::mac::make_executable(to)?;
        return Ok(());
    }
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder)?;
    }
    let fresh = to.with_extension("new");
    fs::copy(from, &fresh)?;
    #[cfg(target_os = "macos")]
    crate::mac::make_executable(&fresh)?;
    let old = to.with_extension("old");
    let _ = fs::remove_file(&old);
    if to.exists() {
        fs::rename(to, &old)?;
    }
    fs::rename(&fresh, to)?;
    let _ = fs::remove_file(&old);
    Ok(())
}

pub fn hook(home: &Path, args: &[String]) -> Result<HookCommand, Failure> {
    let plain = |arg: &String| !arg.is_empty() && arg.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    if args.is_empty() || !args.iter().all(plain) {
        return Err(Failure::new(Failure::BAD_PARAMS, "hook arguments are plain words"));
    }
    let program = shown(&path(home));
    let words: Vec<&str> = std::iter::once("relay").chain(args.iter().map(String::as_str)).collect();
    let default_shell = args.get(1).is_some_and(|agent| agent == "codex");
    if !cfg!(windows) || (!default_shell && git_bash().is_some()) {
        return Ok(HookCommand { command: bash_hook(&program, &words), bash: true });
    }
    let system = system_directory().ok_or_else(|| Failure::new("io", "the system folder is not known"))?;
    Ok(HookCommand { command: plain_hook(&system, &program, &words), bash: false })
}
