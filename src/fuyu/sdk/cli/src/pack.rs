mod archive;
mod contents;
mod names;
#[cfg(windows)]
mod win;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use fuyu_api::{Manifest, PageMisfit, PluginRuntime};

use crate::{Diagnostic, Failed, Options, check};

const MANIFEST: &str = "plugin.toml";
const WASM: &str = "plugin.wasm";
const NODE: &str = "plugin.mjs";
const NODE_LIMIT: u64 = 5 << 20;
const EXAMPLE: &str = "示例 / example: fuyu plugin pack out/demo --out demo.fuyu";
type Files = BTreeMap<String, u64>;

/// 从构建目录生成的本地未审核包。大小按最终文件的字节数计。
#[derive(Debug)]
#[non_exhaustive]
pub struct Packed {
    pub id: String,
    pub version: String,
    pub runtime: PluginRuntime,
    pub file: PathBuf,
    pub bytes: u64,
    pub warnings: Vec<String>,
}

impl std::fmt::Display for Packed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let kind = match self.runtime {
            PluginRuntime::Rust => "Rust 插件 / Rust plugin",
            PluginRuntime::Node => "Node 插件 / Node plugin",
        };
        write!(
            f,
            "本地未审核包 / unreviewed local package\n{} {} · {kind}\n{} ({} 字节 / bytes)",
            self.id, self.version, self.file.display(), self.bytes
        )
    }
}

/// 离线检查并打包已有的构建目录。输出须在目录外，已有文件不会被覆盖。
pub fn pack(dir: &Path, out: &Path) -> Result<Packed, Failed> {
    let target = archive::destination(dir, out)?;
    let (files, mut errors) = contents::scan(dir)?;
    let Some(&size) = files.get(MANIFEST) else {
        errors.push(format!(
            "{}: 根目录缺少清单 / missing root plugin.toml\n  传入 fuyu plugin build 生成的目录 / use the output directory of fuyu plugin build",
            dir.join(MANIFEST).display()
        ));
        return Err(Failed(errors.join("\n")));
    };
    let text = contents::read_manifest(dir, size)?;
    let (manifest, warnings) = validate(dir, &files, &text, errors)?;
    let bytes = archive::write(dir, &files, text.as_bytes(), &target)?;
    Ok(Packed {
        id: manifest.id,
        version: manifest.version,
        runtime: manifest.runtime,
        file: out.to_owned(),
        bytes,
        warnings,
    })
}

fn diagnostic(issue: Diagnostic) -> String {
    format!("{}:{}: {}\n  {}", issue.file.display(), issue.line, issue.message, issue.fix)
}

fn validate(dir: &Path, files: &Files, text: &str, mut errors: Vec<String>) -> Result<(Manifest, Vec<String>), Failed> {
    let mut warnings = Vec::new();
    let checked = errors.is_empty();
    if checked {
        let report = check(&Options { dir: dir.to_owned(), ..Options::default() });
        let wasm = dir.join(WASM);
        errors.extend(report.errors.into_iter()
            .filter(|issue| issue.file != wasm || files.contains_key(WASM))
            .map(diagnostic));
        warnings.extend(report.warnings.into_iter().map(diagnostic));
    }
    let manifest = match toml::from_str::<Manifest>(text) {
        Ok(manifest) => manifest,
        Err(error) => {
            if !checked || errors.is_empty() {
                errors.push(format!("{MANIFEST}: {error}\n  核对字段名和类型 / check field names and types"));
            }
            return Err(Failed(errors.join("\n")));
        }
    };
    if manifest.id.starts_with("@fuyu/") {
        errors.push(format!(
            "{MANIFEST}: {} 使用了官方前缀 / @fuyu/ is reserved\n  改用自己的作者名 / use your own @author/name",
            manifest.id
        ));
    }
    if !files.contains_key(&manifest.icon) && errors.is_empty() {
        errors.push(format!(
            "{MANIFEST}: 找不到图标 / missing icon: {}\n  用 assets/ 下的实际文件名，区分大小写 / match the exact path under assets/",
            manifest.icon
        ));
    }
    errors.extend(scripts_outside_pages(&manifest, files));
    if let Some(point) = manifest.native_page_window() {
        if let Err(why) = point.native_page_fits() {
            let reason = if why == PageMisfit::TooNew { "比当前浮屿支持的 NSH 新 / newer than this Fuyu supports" } else { "缺少有效的 nsh 版本或过旧 / missing or outdated nsh version" };
            errors.push(format!("{MANIFEST}: 原生页面版本不对（{reason}）\n  用当前浮屿支持的 NSH 重新执行 fuyu plugin build / rebuild with fuyu plugin build"));
        }
        if let Ok(Some(path)) = point.native_page() {
            let script = dir.join(path);
            if script.is_file() && let Err(error) = crate::native_page::inspect(&script) {
                errors.push(format!("{path}: {}\n  用 fuyu plugin build 重新构建原生页面 / rebuild the native page with fuyu plugin build", error.0));
            }
        }
        warnings.push(format!(
            "{MANIFEST}: 原生页面仍在试用，仅官方插件和开发者模式（fuyu plugin dev）可用；打包成 .fuyu 安装后会退回画插件的 view，请确认该窗口的 view 可用 / native_page is on trial (official plugins and fuyu plugin dev only); installed .fuyu packages fall back to the plugin's view"
        ));
    }
    if let Err(why) = entry(&manifest, files) {
        errors.push(why);
    }
    if !errors.is_empty() {
        return Err(Failed(errors.join("\n")));
    }
    Ok((manifest, warnings))
}

fn scripts_outside_pages(manifest: &Manifest, files: &Files) -> Vec<String> {
    let pages: Vec<_> = manifest.points.iter()
        .flat_map(|point| [point.web_page(), point.native_page()])
        .filter_map(|page| page.ok().flatten()?.rsplit_once('/'))
        .map(|(folder, _)| format!("{folder}/"))
        .collect();
    files.keys()
        .filter(|name| name.to_lowercase().ends_with(".js") && !pages.iter().any(|folder| name.starts_with(folder)))
        .map(|name| format!("{name}: 脚本只能放在页面的文件夹里 / scripts belong in the folder of a page\n  移出构建目录后重试 / move it out of the build directory"))
        .collect()
}

fn entry(manifest: &Manifest, files: &Files) -> Result<(), String> {
    let (required, other) = match manifest.runtime {
        PluginRuntime::Rust => (WASM, NODE),
        PluginRuntime::Node => (NODE, WASM),
    };
    let runtime = manifest.runtime.as_str();
    if files.contains_key(other) {
        if !files.contains_key(required) {
            return Err(format!(
                "{other}: 与 {MANIFEST} 的 runtime = \"{runtime}\" 不符 / wrong entry for runtime = \"{runtime}\"\n  核对 runtime 或重新构建出 {required} / check runtime or rebuild to produce {required}"
            ));
        }
        return Err(format!(
            "{other}: 发现两个入口 / two entries for runtime = \"{runtime}\"\n  根目录只保留 {required}，移走 {other} / keep only {required} at the root and remove {other}"
        ));
    }
    match files.get(required) {
        None if resources_only(manifest) => Err(format!(
            "{MANIFEST}: pack 暂不支持纯资源包 / resource-only packages are not supported yet\n  请沿用原来的资源包安装方式 / use the existing resource installation workflow"
        )),
        None => Err(format!(
            "{required}: 缺少入口 / missing entry for runtime = \"{runtime}\"\n  重新构建，确保 {required} 在根目录 / rebuild with {required} at the root"
        )),
        Some(0) => Err(format!("{required}: 入口为空 / empty entry\n  重新构建插件 / rebuild the plugin")),
        Some(bytes) if required == NODE && *bytes > NODE_LIMIT => Err(format!(
            "{NODE}: {bytes} 字节超过 5 MiB / exceeds 5 MiB\n  精简依赖后重新构建 / trim dependencies and rebuild"
        )),
        _ => Ok(()),
    }
}

fn resources_only(manifest: &Manifest) -> bool {
    manifest.provides.is_empty() && manifest.commands.is_empty() && manifest.points.is_empty()
        && !["hooks", "listens"].iter().any(|key| manifest.extra.contains_key(*key))
        && ["themes", "fonts", "sounds", "mascots"].iter().any(|key| {
            manifest.extra.get(*key).and_then(|v| v.as_array()).is_some_and(|items| !items.is_empty())
        })
}
