use std::collections::BTreeMap;
use std::fs::{self, File, Metadata};
use std::io::Read;
use std::path::{Path, PathBuf};

use super::{EXAMPLE, Failed, Files, MANIFEST, NODE, WASM, names};

const COUNT: usize = 5000;
const EXPANDED: u64 = 100 << 20;
const REMOVE: &str = "移出构建目录后重试 / move it out of the build directory";
const ROOT_FILES: &[&str] = &[MANIFEST, NODE, WASM, "README.md", "CHANGELOG.md", "LICENSE", "THIRD_PARTY_NOTICES"];

fn unreadable(path: &Path, error: std::io::Error) -> Failed {
    Failed(format!("{}: 读取失败 / cannot read: {error}\n  检查路径和占用情况 / check the path and close programs using it", path.display()))
}

fn metadata(path: &Path) -> Result<Metadata, Failed> {
    let meta = fs::symlink_metadata(path).map_err(|e| unreadable(path, e))?;
    #[cfg(windows)]
    if super::win::reparse_point(&meta) {
        return Err(Failed(format!("{}: 不能用重解析点 / reparse point\n  {REMOVE}", path.display())));
    }
    if !meta.is_dir() && !meta.is_file() {
        return Err(Failed(format!("{}: 不能用链接或特殊文件 / link or special file\n  换成普通文件 / use a regular file", path.display())));
    }
    Ok(meta)
}

pub(super) fn root(dir: &Path) -> Result<PathBuf, Failed> {
    let meta = metadata(dir).map_err(|error| Failed(format!("{error}\n  {EXAMPLE}")))?;
    if !meta.is_dir() {
        return Err(Failed(format!("{}: 需要构建目录 / expected a build directory\n  {EXAMPLE}", dir.display())));
    }
    dir.canonicalize().map_err(|e| unreadable(dir, e))
}

fn allowed(name: &str, directory: bool) -> Result<(), &'static str> {
    match name {
        "assets" if directory => Ok(()),
        "assets" => Err("assets 必须是目录 / assets must be a directory"),
        _ if ROOT_FILES.contains(&name) => {
            if directory { Err("需要普通文件 / expected a regular file") } else { Ok(()) }
        }
        "dist" => Err("不支持旧版 dist，请用新版 Node 工具构建根目录的 plugin.mjs / rebuild with the new Node toolchain to produce plugin.mjs at the root"),
        "fuyu-signature.json" => Err("本地包不带签名 / local packages do not include signatures"),
        _ => Err("构建目录有多余项 / unexpected item in build directory"),
    }
}

pub(super) fn scan(dir: &Path) -> Result<(Files, Vec<String>), Failed> {
    let mut files = Files::new();
    let mut seen = BTreeMap::new();
    let mut problems = Vec::new();
    let mut folders = vec![(dir.to_owned(), String::new())];
    let mut count = 0;
    let mut bytes = 0u64;
    while let Some((folder, prefix)) = folders.pop() {
        for entry in fs::read_dir(&folder).map_err(|e| unreadable(&folder, e))? {
            let entry = entry.map_err(|e| unreadable(&folder, e))?;
            count += 1;
            if count > COUNT {
                return Err(Failed(format!("{}: 项目超过 5000 / more than 5000 entries\n  删减资源 / reduce assets", entry.path().display())));
            }
            let Ok(part) = entry.file_name().into_string() else {
                problems.push(format!("{}: 文件名不是 UTF-8 / invalid UTF-8 name\n  请重命名 / rename it", entry.path().display()));
                continue;
            };
            let name = format!("{prefix}{part}");
            if name.len() > 200 {
                problems.push(format!("{name}: 相对路径超过 200 字节 / path exceeds 200 bytes\n  缩短路径 / shorten the path"));
                continue;
            }
            if let Err(why) = names::component(&part) {
                problems.push(format!("{name:?}: {why}\n  请重命名 / rename it"));
                continue;
            }
            if let Some(previous) = seen.insert(names::folded(&name), name.clone()) {
                problems.push(format!("{name}: 与 {previous} 重名 / name clashes with {previous}\n  换个不同的名字 / rename one beyond case or Unicode normalization"));
                continue;
            }
            let meta = match metadata(&entry.path()) {
                Ok(meta) => meta,
                Err(error) => {
                    problems.push(error.0);
                    continue;
                }
            };
            let valid = if prefix.is_empty() { allowed(&part, meta.is_dir()) } else { names::asset(&part, meta.is_dir()) };
            if let Err(why) = valid {
                if prefix.is_empty()
                    && let Some(correct) = ROOT_FILES.iter().copied().chain(["assets"]).find(|s| *s != part && s.eq_ignore_ascii_case(&part))
                {
                    problems.push(format!("{name}: 大小写不对 / wrong case\n  请改成 {correct} / rename to {correct}"));
                } else {
                    problems.push(format!("{name}: {why}\n  {REMOVE}"));
                }
                continue;
            }
            if meta.is_dir() {
                folders.push((entry.path(), format!("{name}/")));
                continue;
            }
            bytes = bytes.saturating_add(meta.len());
            if bytes > EXPANDED {
                return Err(Failed(format!("{name}: 展开合计超过 100 MiB / total exceeds 100 MiB\n  删减资源 / reduce assets")));
            }
            files.insert(name, meta.len());
        }
    }
    problems.sort();
    Ok((files, problems))
}

pub(super) fn changed(path: &Path) -> Failed {
    Failed(format!("{}: 打包时文件有变化 / file changed during packing\n  等构建完成后重试 / retry after the build finishes", path.display()))
}

pub(super) fn open(path: &Path, size: u64) -> Result<File, Failed> {
    let meta = metadata(path)?;
    if !meta.is_file() || meta.len() != size {
        return Err(changed(path));
    }
    File::open(path).map_err(|e| unreadable(path, e))
}

pub(super) fn read_manifest(dir: &Path, size: u64) -> Result<String, Failed> {
    let path = dir.join(MANIFEST);
    let mut text = String::new();
    open(&path, size)?.take(size + 1).read_to_string(&mut text)
        .map_err(|e| Failed(format!("{MANIFEST}: {e}\n  请检查清单并存为 UTF-8 / check the manifest and save it as UTF-8")))?;
    if text.len() as u64 != size {
        return Err(changed(&path));
    }
    check_header(&path, text.as_bytes())?;
    Ok(text)
}

pub(super) fn check_header(path: &Path, bytes: &[u8]) -> Result<(), Failed> {
    if names::program(&bytes[..bytes.len().min(4)]) {
        return Err(Failed(format!(
            "{}: 检测到程序或脚本 / program or script detected\n  移出该文件并核对构建产物 / remove this file and check the build output",
            path.display()
        )));
    }
    Ok(())
}
