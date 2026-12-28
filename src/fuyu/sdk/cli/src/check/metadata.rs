use std::collections::BTreeSet;
use std::path::{Component, Path};

use fuyu_api::{Command, Manifest, Point, PointEntry, Setting};
use serde_json::Value;

use super::{Document, Report};
use crate::{docs::known_service, manifest_of, new::slug, problems};

const LIST: &str = "运行 fuyu plugin docs 查名字和版本 / use fuyu plugin docs to check names and versions";
const SERVICE: &str = "内置服务用 fuyu plugin docs 查，自定义服务写成 @作者/名字/v1 / use fuyu plugin docs for built-in services, write custom ones as @author/name/v1";
const WORDS: &str = "补齐中英文字 / supply non-empty { zh = \"中文\", en = \"English\" }";
const ID: &str = "使用 @作者/包名，每段最多 64 位 / use @author/name with lowercase letters, digits and hyphens";
const ICON: &str = "把图标放进 assets/ 并改成相对路径 / add an icon under assets/ and use its relative path";

fn blank(value: &Value) -> bool {
    value.as_str().is_none_or(|s| s.trim().is_empty())
}

fn translated(doc: &Document, report: &mut Report, path: &str, value: &Value) {
    for lang in ["zh", "en"] {
        if blank(&value[lang]) {
            let field = format!("{path}.{lang}");
            doc.issue(report, &field, format!("文案缺失 / missing {field}"), WORDS);
        }
    }
}

fn custom_service(id: &str) -> bool {
    id.strip_prefix('@').and_then(|rest| rest.rsplit_once("/v")).is_some_and(|(owner, version)| {
        owner.split_once('/').is_some_and(|(author, name)| slug(author) && slug(name))
            && !version.starts_with('0')
            && !version.is_empty()
            && version.bytes().all(|byte| byte.is_ascii_digit())
    })
}

fn services(doc: &Document, report: &mut Report, fields: &Value) {
    for key in ["uses", "provides"] {
        let mut seen = BTreeSet::new();
        for (index, value) in fields[key].as_array().into_iter().flatten().enumerate() {
            let path = format!("{key}.{index}");
            if !value.as_str().is_some_and(|id| known_service(id) || custom_service(id)) {
                doc.issue(report, &path, format!("{key} 中没有这个服务 / unknown service: {value}"), SERVICE);
            } else if !seen.insert(value.as_str()) {
                doc.issue(report, &path, format!("{key} 重复 / duplicate: {value}"), "只留一项 / keep one entry");
            }
        }
    }
}

fn entries(doc: &Document, report: &mut Report, fields: &Value) {
    let mut seen = BTreeSet::new();
    for key in ["points", "commands", "settings"] {
        let label = if key == "settings" { "key" } else { "id" };
        for (index, item) in fields[key].as_array().into_iter().flatten().enumerate() {
            let path = format!("{key}.{index}");
            let before = report.errors.len();
            translated(doc, report, &format!("{path}.title"), &item["title"]);
            if let Some(help) = item.get("help") {
                translated(doc, report, &format!("{path}.help"), help);
            }
            for (n, option) in item["options"].as_array().into_iter().flatten().enumerate() {
                if option.is_object() {
                    translated(doc, report, &format!("{path}.options.{n}"), option);
                }
            }
            let group = if key == "points" { item["kind"].as_str().unwrap_or_default() } else { key };
            if key == "points" && !Point::ALL.iter().any(|point| point.name() == group) {
                doc.issue(report, &format!("{path}.kind"), format!("接入点不存在 / unknown point: {}", item["kind"]), LIST);
            }
            if blank(&item[label]) {
                doc.issue(report, &format!("{path}.{label}"), format!("{key} 缺少 / missing {label}"), "填入唯一的名字 / use a unique non-empty name");
            } else if !seen.insert((group, item[label].as_str())) {
                doc.issue(report, &format!("{path}.{label}"), format!("{key} 重复 / duplicate {label}: {}", item[label]), "改名或去掉重复项 / rename or remove the duplicate");
            }
            let parsed = match key {
                "points" => serde_json::from_value::<PointEntry>(item.clone()).map(|_| ()),
                "commands" => serde_json::from_value::<Command>(item.clone()).map(|_| ()),
                _ => serde_json::from_value::<Setting>(item.clone()).map(|_| ()),
            };
            if let Err(error) = parsed
                && before == report.errors.len()
            {
                let field = if key == "settings" && serde_json::from_value::<fuyu_api::SettingKind>(item["kind"].clone()).is_err() {
                    format!("{path}.kind")
                } else {
                    path
                };
                doc.issue(report, &field, format!("{key}[{index}]: {error}"), "按指南第 5 至 7 节改字段名、类型或取值 / check field names, types and values in GUIDE §§5–7");
            }
        }
    }
}

fn extras(doc: &Document, report: &mut Report, fields: &Value) {
    if let Some(runtime) = fields.get("runtime")
        && !matches!(runtime.as_str(), Some("rust" | "node"))
    {
        doc.issue(report, "runtime", format!("未知插件类型 / unknown runtime: {runtime}"), "填写 / use \"rust\" or \"node\"");
    }
    if let Some(memory) = fields.get("memory_mb")
        && !memory.as_u64().is_some_and(|mb| (1..=512).contains(&mb))
    {
        doc.issue(report, "memory_mb", "插件内存无效 / invalid memory_mb", "填 1 到 512 的整数 / use an integer from 1 to 512");
    }
    for (index, keyword) in fields["keywords"].as_array().into_iter().flatten().enumerate() {
        if blank(keyword) {
            doc.issue(report, &format!("keywords.{index}"), "关键词无效 / invalid keyword", "填写非空字符串 / supply a non-empty string");
        }
    }
    for (index, system) in fields["systems"].as_array().into_iter().flatten().enumerate() {
        if !matches!(system.as_str(), Some("windows" | "macos")) {
            doc.issue(report, &format!("systems.{index}"), format!("未知系统 / unknown system: {system}"), "填写 / use windows or macos");
        }
    }
    for key in ["categories", "keywords", "systems", "uses", "provides", "points", "commands", "settings"] {
        if let Some(value) = fields.get(key)
            && !value.is_array()
        {
            doc.issue(report, key, format!("{key} 要写成数组 / expected an array"), "把各项放在方括号内 / put the entries inside [...]");
        }
    }
    if fields["categories"].as_array().is_none_or(|items| items.is_empty() || items.iter().any(blank)) {
        doc.issue(report, "categories", "缺分类 / empty categories", "至少填一个分类 / add categories = [\"tools\"]");
    }
}

fn validate(doc: &Document, manifest: &Manifest, dir: &Path, report: &mut Report, already_reported: bool) {
    for problem in problems(manifest, dir) {
        if let Some(index) = manifest.settings.iter().position(|setting| problem.starts_with(&format!("设置 {} 的 show_if", setting.key))) {
            doc.issue(report, &format!("settings.{index}.show_if"), problem, "引用已有的其他设置和值，避免循环 / use an existing key and valid value without cycles");
        } else if let Some(index) = manifest.commands.iter().position(|command| problem.starts_with(&format!("命令 {} 的 ", command.id))) {
            let (key, fix) = if problem.contains("accepts") {
                ("accepts", "只写 text、files、image 或 url / use text, files, image or url")
            } else if problem.contains("opens_files") {
                ("opens_files", "写以点开头的文件后缀 / use a suffix such as .txt")
            } else {
                ("opens_links", "只写链接路径 / use a path such as action/import")
            };
            doc.issue(report, &format!("commands.{index}.{key}"), problem, fix);
        } else if !already_reported {
            doc.issue(report, "", problem, "按指南第 13 节修正清单 / check GUIDE §13");
        }
    }
}

pub(super) fn check(doc: &Document, package: &Value, dir: &Path, report: &mut Report) {
    let fields = &package["metadata"]["fuyu"];
    if !fields.is_object() {
        doc.issue(report, "", "缺插件清单 / missing plugin manifest", "添加 / add [package.metadata.fuyu]");
        return;
    }
    let start = report.errors.len();
    let top = if doc.packed { fields } else { package };
    let prefix = if doc.packed { "" } else { "package." };
    for key in ["version", "license"] {
        if blank(&top[key]) {
            doc.issue(report, &format!("{prefix}{key}"), format!("缺少 / missing {key}"), "填入非空字符串 / supply a non-empty string");
        }
    }
    if let Some(version) = top["version"].as_str()
        && !version.trim().is_empty()
        && (version.len() > 64 || !version.starts_with(|c: char| c.is_ascii_digit()) || version.ends_with('.')
            || !version.bytes().all(|b| b.is_ascii_alphanumeric() || b"-+.".contains(&b)))
    {
        doc.issue(report, &format!("{prefix}version"), format!("版本号无效 / invalid version: {version}"), "使用数字开头的版本号 / use a version such as 0.1.0");
    }
    let name = package["name"].as_str().unwrap_or_default();
    let id = fields["id"].as_str().unwrap_or_default();
    let valid = id.strip_prefix('@').and_then(|rest| rest.split_once('/')).is_some_and(|(author, part)| {
        slug(author) && slug(part) && (doc.packed || name == part)
    });
    if !valid {
        doc.issue(report, "id", format!("插件编号与包名不符或格式错误 / invalid id: {id} (package {name})"), ID);
    }
    for key in ["title", "summary"] {
        translated(doc, report, key, &fields[key]);
    }
    let icon = Path::new(fields["icon"].as_str().unwrap_or_default());
    let local = icon.starts_with("assets") && icon.components().all(|c| matches!(c, Component::Normal(_)));
    if !local || !dir.join(icon).metadata().is_ok_and(|m| m.is_file() && m.len() > 0) {
        doc.issue(report, "icon", format!("图标缺失或路径无效 / invalid icon: {}", icon.display()), ICON);
    }
    services(doc, report, fields);
    entries(doc, report, fields);
    extras(doc, report, fields);
    let already_reported = report.errors.len() != start;
    match manifest_of(package) {
        Ok(manifest) if local => validate(doc, &manifest, dir, report, already_reported),
        Err(error) if !already_reported => doc.issue(report, "", error.0, "核对清单键名和类型 / check field names and types in GUIDE §13"),
        _ => {}
    }
}
