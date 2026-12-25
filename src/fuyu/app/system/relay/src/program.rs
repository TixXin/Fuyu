use std::{
    fs, io,
    path::{Path, PathBuf},
};

use fuyu_relay::{Shell, bash_hook, git_bash, plain_hook, short_path, system_directory, unquoted_hook};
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
    let there = fs::read(to).is_ok_and(|there| there == bytes);
    #[cfg(target_os = "macos")]
    let there = there && !to.is_symlink();
    if there {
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
    if fs::rename(&fresh, to).is_ok() {
        return Ok(());
    }
    let old = aside(to);
    fs::rename(to, &old)?;
    if let Err(error) = fs::rename(&fresh, to) {
        let _ = fs::rename(&old, to);
        return Err(error);
    }
    let _ = fs::remove_file(&old);
    Ok(())
}

fn aside(to: &Path) -> PathBuf {
    std::iter::once("old".to_owned())
        .chain((1..8).map(|n| format!("old{n}")))
        .map(|extension| to.with_extension(extension))
        .find(|old| {
            let _ = fs::remove_file(old);
            !old.exists()
        })
        .unwrap_or_else(|| to.with_extension("old"))
}

pub fn hook(home: &Path, args: &[String]) -> Result<HookCommand, Failure> {
    let plain = |arg: &String| !arg.is_empty() && arg.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    if args.is_empty() || !args.iter().all(plain) {
        return Err(Failure::new(Failure::BAD_PARAMS, "hook arguments are plain words"));
    }
    let place = path(home);
    let program = shown(&place);
    let words: Vec<&str> = std::iter::once("relay").chain(args.iter().map(String::as_str)).collect();
    let shell = args.get(1).map_or(Shell::Any, |agent| Shell::of(agent));
    if !cfg!(windows) || (shell == Shell::Bash && git_bash().is_some()) {
        return Ok(HookCommand { command: bash_hook(&program, &words), bash: true });
    }
    if shell == Shell::Unquoted {
        let short = || unquoted_hook(&short_path(&place)?, &words);
        if let Some(command) = unquoted_hook(&program, &words).or_else(short) {
            return Ok(HookCommand { command, bash: false });
        }
    }
    let system = system_directory().ok_or_else(|| Failure::new("io", "the system folder is not known"))?;
    Ok(HookCommand { command: plain_hook(&system, &program, &words), bash: false })
}
