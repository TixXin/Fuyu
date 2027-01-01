use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use fuyu_api::{Manifest, PluginRuntime};
use serde_json::Value;

use crate::{Failed, manifest_of, native_page, problems, to_toml};

mod used;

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
    pub runtime: PluginRuntime,
    pub wasm_bytes: u64,
}

impl std::fmt::Display for Built {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "打包好了 / built: {} ({})", self.folder.display(), self.runtime.as_str())?;
        if self.runtime == PluginRuntime::Rust {
            write!(f, "（{} 字节 / bytes）", self.wasm_bytes)?;
        }
        Ok(())
    }
}

fn cargo() -> Command {
    Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
}

fn described(manifest_path: &Path) -> Result<(Value, PathBuf, bool), Failed> {
    let text = std::fs::read_to_string(manifest_path)?;
    let raw: Value = toml::from_str(&text).map_err(|error| Failed(format!("Cargo.toml: {error}")))?;
    let package = &raw["package"];
    if let Some(runtime) = package["metadata"]["fuyu"].get("runtime") {
        let runtime: PluginRuntime = serde_json::from_value(runtime.clone())
            .map_err(|error| Failed(format!("Cargo.toml [package.metadata.fuyu]: {error}")))?;
        if runtime == PluginRuntime::Node {
            let name = package["name"].as_str().unwrap_or_default();
            if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')) {
                return Err(Failed(format!("插件包名不对 / invalid package name: {name:?}")));
            }
            return Ok((package.clone(), manifest_path.with_file_name("target"), false));
        }
    }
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
    let optimize = metadata["metadata"]["fuyu"]["optimize-wasm"] == true;
    Ok((package.clone(), PathBuf::from(target), optimize))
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
    if crate::node::selected(&options.dir) {
        return crate::node::id(&options.dir);
    }
    let (package, _, _) = described(&options.dir.join("Cargo.toml")).ok()?;
    manifest_of(&package).ok().map(|manifest| manifest.id)
}

pub fn build(options: &Options) -> Result<Built, Failed> {
    attempt(options, None)
}

pub(crate) fn attempt(options: &Options, mut said: Option<&mut String>) -> Result<Built, Failed> {
    if crate::node::selected(&options.dir) {
        return crate::node::build(options);
    }
    let manifest_path = options.dir.join("Cargo.toml");
    let (package, default_target, optimize) = described(&manifest_path)?;
    let name = package["name"].as_str().unwrap_or_default().to_owned();
    let mut manifest = manifest_of(&package)?;
    let found = problems(&manifest, &options.dir);
    if !found.is_empty() {
        return Err(Failed(found.join("\n")));
    }
    let page = native_page::make(&options.dir, &mut manifest)?;

    let target_dir = options.target_dir.clone().unwrap_or(default_target);
    let folder = options.out.clone().unwrap_or_else(|| target_dir.join("fuyu").join(&name));
    let runtime = manifest.runtime;
    if runtime == PluginRuntime::Node {
        fill(&folder, &options.dir, None, &manifest, page.as_ref())?;
        return Ok(Built { folder, runtime, wasm_bytes: 0 });
    }
    let mut command = cargo();
    command.args(["build", "--release", "--lib", "--target", TARGET, "--manifest-path"]).arg(&manifest_path);
    command.arg("--target-dir").arg(&target_dir);
    for setting in PROFILE {
        command.args(["--config", setting]);
    }
    command.env("CARGO_ENCODED_RUSTFLAGS", wasm_flags());
    if !compile(&mut command, said.as_deref_mut())? {
        return Err(Failed(format!("{name}: 编译没过 / build failed")));
    }

    let wasm = target_dir.join(TARGET).join("release").join(format!("{}.wasm", name.replace('-', "_")));
    if !wasm.is_file() {
        return Err(Failed(format!("没编出 {}：[lib] 里要写 crate-type = [\"cdylib\", \"rlib\"] / no wasm; add the cdylib crate type", wasm.display())));
    }
    let bytes = std::fs::metadata(&wasm)?.len();
    let temporary;
    let artifact = if optimize && bytes > 600 * 1024 {
        temporary = tempfile::tempdir()?;
        let output = temporary.path().join("plugin.wasm");
        let mut tool = cargo();
        tool.args(["run", "--quiet", "--manifest-path"]).arg(&manifest_path)
            .arg("--target-dir").arg(&target_dir)
            .args(["-p", "fuyu-wasm-opt", "--features", "fuyu-wasm-opt/binaryen", "--"]).arg(&wasm).arg(&output);
        if cfg!(target_env = "msvc") {
            let mut flags = std::env::var_os("CL").unwrap_or_default();
            flags.push(" /utf-8");
            tool.env("CL", flags);
        }
        if !compile(&mut tool, said)? {
            return Err(Failed(format!("{name}: 优化插件失败 / failed to optimize plugin")));
        }
        if std::fs::metadata(&output)?.len() < bytes { output } else { wasm }
    } else {
        wasm
    };
    for name in used::services(&std::fs::read(&artifact)?) {
        if !manifest.uses.contains(&name) && !manifest.provides.contains(&name) {
            manifest.uses.push(name);
        }
    }
    fill(&folder, &options.dir, Some(&artifact), &manifest, page.as_ref())?;
    Ok(Built { runtime, wasm_bytes: std::fs::metadata(folder.join("plugin.wasm"))?.len(), folder })
}

fn fill(folder: &Path, source: &Path, wasm: Option<&Path>, manifest: &Manifest, page: Option<&tempfile::TempDir>) -> Result<(), Failed> {
    let written = to_toml(manifest)?;
    std::fs::create_dir_all(folder)?;
    let output = folder.canonicalize()?;
    let input = source.canonicalize()?;
    if input.starts_with(&output) || ["assets", "dist"].iter().any(|part| output.starts_with(input.join(part))) {
        return Err(Failed("输出目录和源码重叠 / choose a separate output folder".into()));
    }
    let dist = folder.join("dist");
    let package = folder.join("package.json");
    if dist.exists() || package.exists() {
        let before = std::fs::read_to_string(folder.join("plugin.toml")).ok()
            .and_then(|text| toml::from_str::<Manifest>(&text).ok());
        if !before.is_some_and(|old| old.id == manifest.id && old.runtime == PluginRuntime::Node) {
            return Err(Failed("输出目录已有其他文件 / choose an empty output folder".into()));
        }
        if dist.exists() {
            std::fs::remove_dir_all(&dist)?;
        }
        if package.is_file() {
            std::fs::remove_file(&package)?;
        }
    }
    let assets = folder.join("assets");
    if assets.exists() {
        std::fs::remove_dir_all(&assets)?;
    }
    copy_tree(&source.join("assets"), &assets)?;
    native_page::place(page, &assets)?;
    for name in SHIPPED {
        let from = source.join(name);
        if from.is_file() {
            std::fs::copy(from, folder.join(name))?;
        }
    }
    let code = folder.join("plugin.wasm");
    if let Some(wasm) = wasm {
        replace(&code, &std::fs::read(wasm)?)?;
    } else {
        if code.is_file() {
            std::fs::remove_file(code)?;
        }
        copy_tree(&source.join("dist"), &dist)?;
        let json = source.join("package.json");
        if json.is_file() {
            std::fs::copy(json, package)?;
        }
    }
    replace(&folder.join("plugin.toml"), written.as_bytes())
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
