mod locations;
mod metadata;
mod size;
mod texts;

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use crate::Options;
use locations::{Locations, line_at};

#[derive(Serialize)]
pub struct Diagnostic {
    pub file: PathBuf,
    pub line: usize,
    pub message: String,
    pub fix: String,
}

#[derive(Default, Serialize)]
pub struct Report {
    pub errors: Vec<Diagnostic>,
    pub warnings: Vec<Diagnostic>,
    pub wasm_bytes: Option<u64>,
}

impl Report {
    fn error(&mut self, file: &Path, line: usize, message: impl Into<String>, fix: impl Into<String>) {
        self.errors.push(Diagnostic { file: file.into(), line, message: message.into(), fix: fix.into() });
    }

    fn read(&mut self, path: &Path, fix: &str) -> Option<String> {
        match std::fs::read_to_string(path) {
            Ok(source) => Some(source),
            Err(error) => {
                self.error(path, 1, error.to_string(), fix);
                None
            }
        }
    }

    fn measure(&mut self, file: &Path, required: bool) {
        let bytes = match std::fs::metadata(file) {
            Ok(meta) if meta.is_file() => meta.len(),
            Err(error) if !required && error.kind() == std::io::ErrorKind::NotFound => return,
            _ => {
                self.error(file, 1, "读不到插件 / missing wasm", "检查输出目录并重新打包 / check --out and rebuild");
                return;
            }
        };
        self.wasm_bytes = Some(bytes);
        if bytes > 600 * 1024 {
            let hard = bytes > 1024 * 1024;
            let limit = if hard { 1024 * 1024 } else { 600 * 1024 };
            let issue = Diagnostic {
                file: file.into(),
                line: 1,
                message: format!("{bytes} 超过 {limit} 字节 / {bytes} bytes exceeds {limit}"),
                fix: "精简依赖后重新打包，见指南第 14 节 / trim dependencies and rebuild, see GUIDE §14".into(),
            };
            if hard { self.errors.push(issue) } else { self.warnings.push(issue) }
        }
    }
}

struct Document<'a> {
    path: &'a Path,
    source: &'a str,
    positions: Locations,
    packed: bool,
}

impl Document<'_> {
    fn line(&self, field: &str) -> usize {
        let key = if self.packed || field.starts_with("package.") || field.starts_with("lib.") {
            field.to_owned()
        } else {
            format!("package.metadata.fuyu.{field}")
        };
        self.positions.line(self.source, &key)
    }

    fn issue(&self, report: &mut Report, field: &str, message: impl Into<String>, fix: impl Into<String>) {
        report.error(self.path, self.line(field), message, fix);
    }
}

fn workspace(dir: &Path) -> Option<(PathBuf, Value)> {
    for root in dir.ancestors() {
        let Ok(text) = std::fs::read_to_string(root.join("Cargo.toml")) else { continue };
        if let Ok(document) = toml::from_str::<Value>(&text)
            && let Some(workspace) = document.get("workspace")
        {
            return Some((root.to_owned(), workspace["package"].clone()));
        }
    }
    None
}

fn inspect(options: &Options, report: &mut Report) {
    let dir = &options.dir;
    let packed = !dir.join("Cargo.toml").exists() && dir.join("plugin.toml").is_file();
    let file = dir.join(if packed { "plugin.toml" } else { "Cargo.toml" });
    let Some(source) = report.read(&file, "指定插件文件夹 / use a plugin directory") else { return };
    let parsed = toml::from_str::<Value>(&source).and_then(|value| toml::from_str::<Locations>(&source).map(|positions| (value, positions)));
    let (value, positions) = match parsed {
        Ok(result) => result,
        Err(error) => {
            let line = line_at(&source, error.span().map_or(0, |span| span.start));
            report.error(&file, line, error.message(), "按提示修正 TOML / correct the TOML syntax here");
            return;
        }
    };
    let doc = Document { path: &file, source: &source, positions, packed };
    let mut package = if packed {
        serde_json::json!({ "metadata": { "fuyu": &value } })
    } else {
        value["package"].clone()
    };
    let absolute = std::path::absolute(dir).unwrap_or_else(|_| dir.clone());
    let workspace = if packed { None } else { workspace(&absolute) };
    let (root, inherited) = workspace.unwrap_or((absolute, Value::Null));
    if !packed {
        for field in ["license", "repository", "version"] {
            if package[field]["workspace"] == true {
                package[field] = inherited[field].clone();
            }
        }
    }
    metadata::check(&doc, &package, dir, report);
    if !packed
        && report.errors.is_empty()
        && let Ok(mut manifest) = crate::manifest_of(&package)
        && let Err(error) = crate::native_page::make(dir, &mut manifest)
    {
        doc.issue(report, "points", error.0, "按上面的提示修好原生页面后重新检查 / fix the native page as described above and check again");
    }
    if package["metadata"]["fuyu"]["runtime"] == "node" {
        if packed {
            size::check(dir, true, report);
        }
        return;
    }
    if !packed && !value["lib"]["crate-type"].as_array().is_some_and(|types| types.iter().any(|kind| kind == "cdylib")) {
        doc.issue(report, "lib.crate-type", "没有 wasm 库目标 / missing cdylib", "在 [lib] 下填写 / set crate-type = [\"cdylib\", \"rlib\"] under [lib]");
    }
    let name = package["name"].as_str().unwrap_or_default();
    let target = options.target_dir.clone().or_else(|| std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from)).unwrap_or_else(|| root.join("target"));
    let direct = dir.join("plugin.wasm");
    let wasm = if let Some(out) = &options.out {
        out.join("plugin.wasm")
    } else if packed || direct.is_file() || !crate::new::slug(name) {
        direct
    } else {
        target.join("fuyu").join(name).join("plugin.wasm")
    };
    report.measure(&wasm, packed || options.out.is_some());
    size::check(dir, packed, report);
}

pub fn check(options: &Options) -> Report {
    let mut report = Report::default();
    inspect(options, &mut report);
    if options.dir.join("Cargo.toml").is_file() {
        texts::check(&options.dir, &mut report);
    }
    report
}
