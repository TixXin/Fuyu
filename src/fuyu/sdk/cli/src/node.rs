use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

use fuyu_api::{Manifest, PluginRuntime};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{Built, Failed, Options, manifest_of, native_page, problems, to_toml};

const EXAMPLE: &str = include_str!("../../node/examples/counter/package.json");
const FILES: &[(&str, &str)] = &[
    ("src/index.ts", include_str!("../../node/examples/counter/src/index.ts")),
    ("text/zh.toml", include_str!("../../node/examples/counter/text/zh.toml")),
    ("text/en.toml", include_str!("../../node/examples/counter/text/en.toml")),
    ("assets/icon.svg", include_str!("../../node/examples/counter/assets/icon.svg")),
    ("GUIDE.md", include_str!("../../node/GUIDE.md")),
    ("README.md", include_str!("../../node/examples/counter/README.md")),
    (".gitignore", "target/\nnode_modules/\n.nsh/\n"),
];

pub fn scaffold(dir: &Path, author: &str, sdk: Option<&str>) -> Result<(), Failed> {
    let name = dir.file_name().and_then(|part| part.to_str()).unwrap_or_default();
    let slug = |s: &str| {
        s.starts_with(|c: char| c.is_ascii_lowercase())
            && s.len() <= 64
            && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    };
    if !slug(name) || !slug(author) {
        return Err(Failed(format!("作者或名字不对 / bad author or name: @{author}/{name}")));
    }
    if dir.exists() && fs::read_dir(dir)?.next().is_some() {
        return Err(Failed(format!("目录不是空的 / directory is not empty: {}", dir.display())));
    }
    let mut package: Value = serde_json::from_str(EXAMPLE)?;
    package["name"] = format!("@{author}/{name}").into();
    let title = json!({ "zh": name, "en": name });
    package["fuyu"]["points"][0]["title"] = title.clone();
    package["fuyu"]["title"] = title;
    let dependency = if let Some(root) = sdk {
        let root = Path::new(root);
        let node = if root.join("node/package.json").is_file() { root.join("node") } else { root.to_owned() };
        let meta: Value = serde_json::from_slice(&fs::read(node.join("package.json"))?)?;
        if meta["name"] != "@fuyu-app/plugin" {
            return Err(Failed("开发包不对 / expected @fuyu-app/plugin under --sdk".into()));
        }
        format!("file:{}", std::path::absolute(node)?.to_string_lossy().replace('\\', "/"))
    } else {
        let meta: Value = serde_json::from_str(include_str!("../../node/package.json"))?;
        meta["version"].as_str().unwrap_or(env!("CARGO_PKG_VERSION")).to_owned()
    };
    package["devDependencies"]["@fuyu-app/plugin"] = dependency.into();
    for (file, text) in FILES {
        let dest = dir.join(file);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        let text = if *file == "README.md" { text.replacen("计数器 / Counter", name, 1) } else { (*text).to_owned() };
        fs::OpenOptions::new().write(true).create_new(true).open(dest)?.write_all(text.as_bytes())?;
    }
    fs::write(dir.join("package.json"), serde_json::to_string_pretty(&package)? + "\n")?;
    Ok(())
}

fn read(dir: &Path) -> Result<Value, Failed> {
    Ok(serde_json::from_slice(&fs::read(dir.join("package.json"))?)?)
}

pub fn selected(dir: &Path) -> bool {
    dir.join("package.json").is_file()
        && (!dir.join("Cargo.toml").is_file() || read(dir).is_ok_and(|p| p.get("fuyu").is_some()))
}

pub(crate) fn id(dir: &Path) -> Option<String> {
    read(dir).ok()?["name"].as_str().filter(|s| !s.contains(['\n', '\r'])).map(str::to_owned)
}

pub(crate) fn extra_source(dir: &Path) -> Option<PathBuf> {
    let package = read(dir).ok()?;
    let path = relative(package["main"].as_str()?).ok()?;
    (!path.starts_with("src") && dir.join(path).is_file()).then(|| dir.join(path))
}

fn relative(name: &str) -> Result<&Path, Failed> {
    let path = Path::new(name);
    if name.is_empty() || name.contains(['\\', ':']) || !path.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir)) {
        return Err(Failed(format!("要写包内相对路径 / expected a package-relative path: {name}")));
    }
    Ok(path)
}

fn checked_file(dir: &Path, name: &str) -> Result<PathBuf, Failed> {
    let path = dir.join(relative(name)?);
    if !path.is_file() || !path.canonicalize()?.starts_with(dir.canonicalize()?) {
        return Err(Failed(format!("找不到包内文件 / missing package file: {name}")));
    }
    Ok(path)
}

fn associations(manifest: &mut Manifest) -> Result<(), Failed> {
    let Some(files) = manifest.extra.remove("files") else { return Ok(()) };
    let bad = || Failed("files 要写扩展名和命令 / expected files: [{extension, command}]".into());
    let mut seen = BTreeSet::new();
    for file in files.as_array().ok_or_else(bad)? {
        let ext = file["extension"].as_str().ok_or_else(bad)?;
        let id = file["command"].as_str().ok_or_else(bad)?;
        if !seen.insert(ext) || manifest.commands.iter().any(|c| c.opens_files.iter().any(|s| s == ext)) {
            return Err(Failed(format!("文件关联冲突 / conflicting file association: {ext}")));
        }
        let command = manifest.commands.iter_mut().find(|c| c.id == id).ok_or_else(bad)?;
        command.opens_files.push(ext.to_owned());
    }
    Ok(())
}

fn describe(dir: &Path, package: &Value) -> Result<Manifest, Failed> {
    let mut fuyu = package["fuyu"].clone();
    if package["type"] != "module" || fuyu["runtime"] != "node" {
        return Err(Failed("Node 插件要明确声明类型 / expected type=module and fuyu.runtime=node".into()));
    }
    let name = package["name"].as_str().unwrap_or_default();
    if fuyu.get("id").is_some() && fuyu["id"] != name {
        return Err(Failed("插件名与 id 不一致 / name and fuyu.id differ".into()));
    }
    for key in ["name", "version", "license"] {
        if package[key].as_str().is_none_or(|text| text.trim().is_empty()) {
            return Err(Failed(format!("package.json 缺少 / missing {key}")));
        }
    }
    fuyu["id"] = name.into();
    let mut description = package.clone();
    description["metadata"] = json!({ "fuyu": fuyu });
    if let Some(repository) = package["repository"].get("url") {
        description["repository"] = repository.clone();
    }
    let mut manifest = manifest_of(&description)
        .map_err(|e| Failed(e.0.replace("[package.metadata.fuyu]", "package.json fuyu")))?;
    associations(&mut manifest)?;
    let version = &manifest.version;
    if version.len() > 64 || !version.starts_with(|c: char| c.is_ascii_digit()) || version.ends_with('.')
        || !version.bytes().all(|b| b.is_ascii_alphanumeric() || b"-+.".contains(&b))
    {
        return Err(Failed(format!("版本号不对 / invalid version: {version}")));
    }
    if !(1..=512).contains(&manifest.memory_mb) {
        return Err(Failed("内存范围 / memory_mb: 1–512".into()));
    }
    if manifest.systems.iter().any(|s| !matches!(s.as_str(), "macos" | "windows")) {
        return Err(Failed("系统名不对 / systems: windows, macos".into()));
    }
    for path in std::iter::once(&manifest.icon)
        .chain(manifest.commands.iter().filter_map(|c| c.icon.as_ref()))
        .chain(manifest.points.iter().filter_map(|p| p.icon.as_ref()))
    {
        asset(dir, path)?;
    }
    if let Some(paths) = manifest.extra.get("screenshots") {
        for path in serde_json::from_value::<Vec<String>>(paths.clone())? {
            asset(dir, &path)?;
        }
    }
    let found = problems(&manifest, dir);
    if !found.is_empty() {
        return Err(Failed(found.join("\n")));
    }
    Ok(manifest)
}

fn asset(dir: &Path, path: &str) -> Result<(), Failed> {
    if !relative(path)?.starts_with("assets") {
        return Err(Failed(format!("资源要放在 assets / expected a file under assets: {path}")));
    }
    checked_file(dir, path)?;
    Ok(())
}

fn texts(dir: &Path, language: &str) -> Result<BTreeMap<String, String>, Failed> {
    let name = format!("text/{language}.toml");
    let source = fs::read_to_string(checked_file(dir, &name)?)?;
    let table: toml::Table = toml::from_str(&source).map_err(|e| Failed(format!("{name}: {e}")))?;
    let mut result = BTreeMap::new();
    let mut add = |key: String, value: &toml::Value| -> Result<(), Failed> {
        let text = value.as_str().ok_or_else(|| Failed(format!("{name}: {key} 要写文字 / expected text")))?;
        if result.insert(key.clone(), text.to_owned()).is_some() {
            return Err(Failed(format!("{name}: 重复的键 / duplicate key: {key}")));
        }
        Ok(())
    };
    for (key, value) in table {
        if let Some(section) = value.as_table() {
            for (sub, word) in section {
                add(format!("{key}.{sub}"), word)?;
            }
        } else {
            add(key, &value)?;
        }
    }
    Ok(result)
}

#[derive(Deserialize)]
struct Bundle {
    code: String,
    uses: Vec<String>,
    dynamic: bool,
}

fn bundle(dir: &Path, package: &Value) -> Result<Bundle, Failed> {
    let main = match package.get("main") {
        None => "src/index.ts",
        Some(entry) => entry.as_str().ok_or_else(|| Failed("入口不对 / main must be a string".into()))?,
    };
    let path = checked_file(dir, main)?;
    if !matches!(path.extension().and_then(|s| s.to_str()), Some("ts" | "mts" | "mjs" | "js")) {
        return Err(Failed(format!("入口不对 / expected TypeScript or ESM: {main}")));
    }
    let zh = texts(dir, "zh")?;
    let en = texts(dir, "en")?;
    if zh.keys().ne(en.keys()) {
        let keys = |map: &BTreeMap<String, String>| map.keys().cloned().collect::<BTreeSet<_>>();
        let different: Vec<_> = keys(&zh).symmetric_difference(&keys(&en)).cloned().collect();
        return Err(Failed(format!("中英文键不一致 / text keys differ: {}", different.join(", "))));
    }
    let names: Value = serde_json::from_str(include_str!("../../node/generated/names.json"))?;
    let input = json!({ "main": main, "texts": { "zh": zh, "en": en }, "names": names });
    let mut child = Command::new("node")
        .current_dir(dir)
        .args(["--input-type=module", "--eval", include_str!("bundle.mjs")])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
        .spawn().map_err(|e| Failed(format!("无法启动 Node / could not start Node: {e}")))?;
    let sent = child.stdin.take().expect("piped input").write_all(input.to_string().as_bytes());
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(Failed(format!("Node 插件打包失败 / Node bundle failed\n{}", String::from_utf8_lossy(&output.stderr))));
    }
    sent?;
    let bundle: Bundle = serde_json::from_slice(&output.stdout)?;
    if bundle.code.len() > 5 << 20 {
        return Err(Failed("入口超过 5 MiB / plugin.mjs exceeds 5 MiB".into()));
    }
    Ok(bundle)
}

struct Prepared {
    manifest: Manifest,
    written: String,
    code: String,
    page: Option<tempfile::TempDir>,
}

fn prepare(dir: &Path) -> Result<Prepared, Failed> {
    let package = read(dir)?;
    let mut manifest = describe(dir, &package)?;
    let bundle = bundle(dir, &package)?;
    for name in bundle.uses {
        if !manifest.uses.contains(&name) {
            manifest.uses.push(name);
        }
    }
    if bundle.dynamic {
        eprintln!("认不出动态调用的服务，请写进 fuyu.uses，清单外的调用会被拒绝 / list dynamically chosen services in fuyu.uses, undeclared calls are refused");
    }
    let page = native_page::make(dir, &mut manifest)?;
    let written = to_toml(&manifest)?;
    Ok(Prepared { manifest, written, code: bundle.code, page })
}

pub fn check(dir: &Path) -> Result<(), Failed> {
    prepare(dir)?;
    assets(&dir.join("assets"), None)
}

pub(crate) fn assets(from: &Path, to: Option<&Path>) -> Result<(), Failed> {
    if fs::symlink_metadata(from)?.file_type().is_symlink() {
        return Err(Failed(format!("资源不能用符号链接 / symlink in assets: {}", from.display())));
    }
    if from.is_file() {
        let ext = from.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
        if matches!(ext.as_str(), "node" | "exe" | "dll" | "dylib" | "so" | "msi" | "wasm" | "mjs") {
            return Err(Failed(format!("不支持的资源 / unsupported asset: {}", from.display())));
        }
        if let Some(to) = to {
            fs::copy(from, to)?;
        }
    } else if from.is_dir() && from.file_name().is_none_or(|n| n != "node_modules") {
        if let Some(to) = to {
            fs::create_dir_all(to)?;
        }
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            assets(&entry.path(), to.map(|p| p.join(entry.file_name())).as_deref())?;
        }
    } else {
        return Err(Failed(format!("资源路径不对 / invalid asset: {}", from.display())));
    }
    Ok(())
}

fn install(dir: &Path, folder: &Path, Prepared { manifest, written, code, page }: &Prepared) -> Result<(), Failed> {
    let parent = folder.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let root = dir.canonicalize()?;
    let dest = parent.canonicalize()?.join(folder.file_name().ok_or_else(|| Failed("输出目录不对 / invalid output".into()))?);
    if root.starts_with(&dest) || ["src", "assets", "text", "node_modules"].iter().any(|part| dest.starts_with(root.join(part))) {
        return Err(Failed("输出目录和源码重叠 / choose a separate output folder".into()));
    }
    if folder.exists() {
        let old = fs::read_to_string(folder.join("plugin.toml")).ok().and_then(|s| toml::from_str::<Manifest>(&s).ok());
        let mut populated = false;
        for entry in fs::read_dir(folder)? {
            populated = true;
            let name = entry?.file_name();
            if !matches!(name.to_str(), Some("assets" | "plugin.toml" | "plugin.wasm" | "plugin.mjs" | "README.md" | "CHANGELOG.md" | "LICENSE" | "THIRD_PARTY_NOTICES")) {
                return Err(Failed(format!("输出目录有其他文件 / unexpected file in output: {}", name.to_string_lossy())));
            }
        }
        if folder.is_symlink() || (populated && old.is_none_or(|m| m.id != manifest.id)) {
            return Err(Failed("请选空目录或同一插件的输出 / choose an empty folder or previous output".into()));
        }
    }
    let stage = parent.join(format!(".fuyu-new-{}", std::process::id()));
    let previous = parent.join(format!(".fuyu-old-{}", std::process::id()));
    if previous.exists() {
        return Err(Failed(format!("上次的输出还在 / previous output retained: {}", previous.display())));
    }
    fs::create_dir(&stage)?;
    let result = (|| -> Result<(), Failed> {
        assets(&dir.join("assets"), Some(&stage.join("assets")))?;
        native_page::place(page.as_ref(), &stage.join("assets"))?;
        for name in ["README.md", "CHANGELOG.md", "LICENSE"] {
            if dir.join(name).is_file() {
                fs::copy(checked_file(dir, name)?, stage.join(name))?;
            }
        }
        let mut notices = String::from("@fuyu-app/plugin\n");
        notices.push_str(include_str!("../../node/LICENSE"));
        if dir.join("THIRD_PARTY_NOTICES").is_file() {
            notices.push('\n');
            notices.push_str(&fs::read_to_string(checked_file(dir, "THIRD_PARTY_NOTICES")?)?);
        }
        fs::write(stage.join("THIRD_PARTY_NOTICES"), notices)?;
        fs::write(stage.join("plugin.mjs"), code)?;
        fs::write(stage.join("plugin.toml"), written)?;
        let replacing = folder.exists();
        if replacing {
            fs::rename(folder, &previous)?;
        }
        if let Err(error) = fs::rename(&stage, folder) {
            if replacing {
                fs::rename(&previous, folder)?;
            }
            return Err(error.into());
        }
        if replacing {
            fs::remove_dir_all(&previous)?;
        }
        Ok(())
    })();
    if result.is_err() && stage.exists() {
        fs::remove_dir_all(&stage)?;
    }
    result
}

pub(crate) fn build(options: &Options) -> Result<Built, Failed> {
    let dir = &options.dir;
    let prepared = prepare(dir)?;
    let target = options.target_dir.clone().unwrap_or_else(|| dir.join("target"));
    let name = prepared.manifest.id.rsplit('/').next().unwrap_or_default();
    let folder = options.out.clone().unwrap_or_else(|| target.join("fuyu").join(name));
    install(dir, &folder, &prepared)?;
    Ok(Built { folder, runtime: PluginRuntime::Node, wasm_bytes: 0 })
}
