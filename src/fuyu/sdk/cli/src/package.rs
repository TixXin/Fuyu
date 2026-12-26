use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::Value;

use crate::{Failed, manifest_of, problems, to_toml};

pub const STACK_BYTES: u32 = 128 * 1024;
const SAID_LINES: usize = 40;
const SAID_CHARS: usize = 4000;
const TARGET: &str = "wasm32-wasip1";
const PROFILE: [&str; 5] = [
    "profile.release.opt-level=\"z\"",
    "profile.release.lto=true",
    "profile.release.codegen-units=1",
    "profile.release.strip=true",
    "profile.release.panic=\"abort\"",
];
const SHIPPED: [&str; 3] = ["README.md", "CHANGELOG.md", "LICENSE"];

#[derive(Default)]
pub struct Options {
    pub dir: PathBuf,
    pub target_dir: Option<PathBuf>,
    pub out: Option<PathBuf>,
}

#[derive(Debug)]
pub struct Built {
    pub folder: PathBuf,
    pub wasm_bytes: u64,
}

fn cargo() -> Command {
    Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
}

fn described(manifest_path: &Path) -> Result<(Value, PathBuf), Failed> {
    let output = cargo().args(["metadata", "--no-deps", "--format-version", "1", "--manifest-path"]).arg(manifest_path).output()?;
    if !output.status.success() {
        return Err(Failed(String::from_utf8_lossy(&output.stderr).into_owned()));
    }
    let metadata: Value = serde_json::from_slice(&output.stdout)?;
    let wanted = manifest_path.canonicalize()?;
    let package = metadata["packages"]
        .as_array()
        .and_then(|packages| {
            packages.iter().find(|package| {
                package["manifest_path"].as_str().and_then(|path| Path::new(path).canonicalize().ok()).is_some_and(|path| path == wanted)
            })
        })
        .ok_or_else(|| Failed(format!("{} 不是一个包 / is not a package", manifest_path.display())))?;
    let target = metadata["target_directory"].as_str().unwrap_or("target");
    Ok((package.clone(), PathBuf::from(target)))
}

pub(crate) fn excerpt(lines: impl IntoIterator<Item = String>) -> String {
    let from_the_error = lines.into_iter().skip_while(|line| !line.starts_with("error"));
    let said = from_the_error.take(SAID_LINES).collect::<Vec<_>>().join("\n");
    said.chars().take(SAID_CHARS).collect()
}

fn wasm_flags() -> String {
    let mut flags: Vec<String> = match std::env::var("CARGO_ENCODED_RUSTFLAGS") {
        Ok(encoded) => encoded.split('\u{1f}').filter(|flag| !flag.is_empty()).map(str::to_owned).collect(),
        Err(_) => std::env::var("RUSTFLAGS").unwrap_or_default().split_whitespace().map(str::to_owned).collect(),
    };
    flags.push(format!("-Clink-arg=-zstack-size={STACK_BYTES}"));
    flags.push("-Clink-arg=--compress-relocations".to_owned());
    flags.join("\u{1f}")
}

fn compile(command: &mut Command, said: Option<&mut String>) -> Result<bool, Failed> {
    let Some(said) = said else { return Ok(command.status()?.success()) };
    let mut child = command.stderr(Stdio::piped()).spawn()?;
    let lines = child.stderr.take().map(|stderr| BufReader::new(stderr).lines().map_while(Result::ok).inspect(|line| eprintln!("{line}")).collect::<Vec<_>>());
    let good = child.wait()?.success();
    if !good {
        *said = excerpt(lines.unwrap_or_default());
    }
    Ok(good)
}

pub(crate) fn id_of(options: &Options) -> Option<String> {
    let (package, _) = described(&options.dir.join("Cargo.toml")).ok()?;
    manifest_of(&package).ok().map(|manifest| manifest.id)
}

pub fn build(options: &Options) -> Result<Built, Failed> {
    attempt(options, None)
}

pub(crate) fn attempt(options: &Options, said: Option<&mut String>) -> Result<Built, Failed> {
    let manifest_path = options.dir.join("Cargo.toml");
    let (package, default_target) = described(&manifest_path)?;
    let name = package["name"].as_str().unwrap_or_default().to_owned();
    let manifest = manifest_of(&package)?;
    let found = problems(&manifest, &options.dir);
    if !found.is_empty() {
        return Err(Failed(found.join("\n")));
    }

    let target_dir = options.target_dir.clone().unwrap_or(default_target);
    let mut command = cargo();
    command.args(["build", "--release", "--lib", "--target", TARGET, "--manifest-path"]).arg(&manifest_path);
    command.arg("--target-dir").arg(&target_dir);
    for setting in PROFILE {
        command.args(["--config", setting]);
    }
    command.env("CARGO_ENCODED_RUSTFLAGS", wasm_flags());
    if !compile(&mut command, said)? {
        return Err(Failed(format!("{name}: 编译没过 / build failed")));
    }

    let wasm = target_dir.join(TARGET).join("release").join(format!("{}.wasm", name.replace('-', "_")));
    if !wasm.is_file() {
        return Err(Failed(format!("没编出 {}：[lib] 里要写 crate-type = [\"cdylib\", \"rlib\"] / no wasm; add the cdylib crate type", wasm.display())));
    }
    let folder = options.out.clone().unwrap_or_else(|| target_dir.join("fuyu").join(&name));
    fill(&folder, &options.dir, &wasm, &to_toml(&manifest)?)?;
    Ok(Built { wasm_bytes: std::fs::metadata(folder.join("plugin.wasm"))?.len(), folder })
}

fn fill(folder: &Path, source: &Path, wasm: &Path, manifest: &str) -> Result<(), Failed> {
    std::fs::create_dir_all(folder)?;
    let assets = folder.join("assets");
    if assets.exists() {
        std::fs::remove_dir_all(&assets)?;
    }
    copy_tree(&source.join("assets"), &assets)?;
    for name in SHIPPED {
        let from = source.join(name);
        if from.is_file() {
            std::fs::copy(from, folder.join(name))?;
        }
    }
    replace(&folder.join("plugin.wasm"), &std::fs::read(wasm)?)?;
    replace(&folder.join("plugin.toml"), manifest.as_bytes())
}

fn replace(path: &Path, bytes: &[u8]) -> Result<(), Failed> {
    let staged = path.with_extension("tmp");
    std::fs::write(&staged, bytes)?;
    std::fs::rename(staged, path)?;
    Ok(())
}

fn copy_tree(from: &Path, to: &Path) -> Result<(), Failed> {
    if !from.is_dir() {
        return Ok(());
    }
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}
