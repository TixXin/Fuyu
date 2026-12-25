use std::{
    fs::{self, Permissions},
    io::Write,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
};

use crate::program::{hook, path, place};

struct Home(PathBuf);

impl Home {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("fuyu o'hare $HOME & 浮屿 {}-{number}", std::process::id());
        let home = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join("bin")).unwrap();
        Self(home)
    }

    fn program(&self, text: &str) {
        fs::write(path(&self.0), text).unwrap();
        fs::set_permissions(path(&self.0), Permissions::from_mode(0o755)).unwrap();
    }

    fn run(&self, shell: &Path, words: &[&str]) -> Output {
        let words: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
        let hook = hook(&self.0, &words).unwrap();
        assert!(hook.bash);
        let mut child = Command::new(shell)
            .args(["-c", &hook.command])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let _ = child.stdin.take().unwrap().write_all(b"{}");
        child.wait_with_output().unwrap()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn shells() -> Vec<&'static Path> {
    let known = ["/bin/sh", "/bin/bash", "/bin/zsh", "/opt/homebrew/bin/fish", "/usr/local/bin/fish"];
    let found: Vec<&Path> = known.into_iter().map(Path::new).filter(|shell| shell.is_file()).collect();
    assert!(found.len() >= 3, "{found:?}");
    found
}

fn is_quiet(output: &Output) -> bool {
    output.status.success() && output.stderr.is_empty()
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn a_hook_runs_in_every_shell_from_a_folder_with_an_odd_name() {
    let home = Home::new();
    home.program("#!/bin/sh\nprintf '%s|' \"$@\"\ncat\n");
    for shell in shells() {
        let output = home.run(shell, &["approval", "claudeCode"]);
        assert!(is_quiet(&output), "{shell:?}: {output:?}");
        assert_eq!(String::from_utf8(output.stdout).unwrap(), "relay|approval|claudeCode|{}", "{shell:?}");
    }
}

#[test]
fn a_hook_whose_program_is_broken_or_gone_never_troubles_the_agent() {
    let home = Home::new();
    for shell in shells() {
        home.program("#!/bin/sh\necho trouble >&2\nexit 3\n");
        let broken = home.run(shell, &["approval", "codex"]);
        assert!(is_quiet(&broken) && broken.stdout.is_empty(), "{shell:?}: {broken:?}");
        fs::set_permissions(path(&home.0), Permissions::from_mode(0o644)).unwrap();
        let refused = home.run(shell, &["approval", "codex"]);
        assert!(is_quiet(&refused) && refused.stdout.is_empty(), "{shell:?}: {refused:?}");
        fs::remove_file(path(&home.0)).unwrap();
        let gone = home.run(shell, &["approval", "codex"]);
        assert!(is_quiet(&gone) && gone.stdout.is_empty(), "{shell:?}: {gone:?}");
    }
}

#[test]
fn the_program_put_in_place_can_be_run_and_is_replaced_when_it_changes() {
    let home = Home::new();
    let (bundled, there) = (home.0.join("bundled"), path(&home.0));
    fs::write(&bundled, "one").unwrap();
    fs::set_permissions(&bundled, Permissions::from_mode(0o644)).unwrap();
    place(&bundled, &there).unwrap();
    assert_eq!((fs::read(&there).unwrap(), mode(&there)), (b"one".to_vec(), 0o755));
    fs::set_permissions(&there, Permissions::from_mode(0o600)).unwrap();
    place(&bundled, &there).unwrap();
    assert_eq!(mode(&there), 0o755);
    fs::write(&bundled, "two").unwrap();
    place(&bundled, &there).unwrap();
    assert_eq!((fs::read(&there).unwrap(), mode(&there)), (b"two".to_vec(), 0o755));
    let left: Vec<_> = fs::read_dir(home.0.join("bin")).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    assert_eq!(left, ["fuyu"]);
}

#[test]
fn the_program_put_in_place_gets_exact_mode_on_a_regular_file() {
    let home = Home::new();
    let (bundled, there) = (home.0.join("bundled"), path(&home.0));
    fs::write(&bundled, "one").unwrap();
    fs::set_permissions(&bundled, Permissions::from_mode(0o666)).unwrap();
    place(&bundled, &there).unwrap();
    assert_eq!(mode(&there), 0o755);

    for bad in [0o777, 0o775, 0o411] {
        fs::set_permissions(&there, Permissions::from_mode(bad)).unwrap();
        place(&bundled, &there).unwrap();
        assert_eq!(mode(&there), 0o755, "{bad:o}");
    }
}

#[test]
fn a_link_to_a_program_that_cannot_be_run_gives_way_to_a_real_copy() {
    let home = Home::new();
    let (bundled, there, target) = (home.0.join("bundled"), path(&home.0), home.0.join("elsewhere"));
    for file in [&bundled, &target] {
        fs::write(file, "one").unwrap();
        fs::set_permissions(file, Permissions::from_mode(0o644)).unwrap();
    }
    std::os::unix::fs::symlink(&target, &there).unwrap();
    place(&bundled, &there).unwrap();
    assert!(fs::symlink_metadata(&there).unwrap().is_file());
    assert_eq!((fs::read(&there).unwrap(), mode(&there), mode(&target)), (b"one".to_vec(), 0o755, 0o644));
}

#[test]
fn a_hook_finds_the_program_at_every_moment_of_an_update() {
    let home = Home::new();
    let there = path(&home.0);
    let bundled = [home.0.join("old one"), home.0.join("new one")];
    for file in &bundled {
        fs::write(file, file.to_string_lossy().as_bytes()).unwrap();
    }
    place(&bundled[0], &there).unwrap();
    let done = AtomicBool::new(false);
    let missed = std::thread::scope(|scope| {
        let watching = scope.spawn(|| {
            let mut missed = 0;
            while !done.load(Ordering::Relaxed) {
                missed += u32::from(!there.exists());
            }
            missed
        });
        for update in 1..200 {
            place(&bundled[update % 2], &there).unwrap();
        }
        done.store(true, Ordering::Relaxed);
        watching.join().unwrap()
    });
    assert_eq!(missed, 0);
}
