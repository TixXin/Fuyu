use std::collections::BTreeMap;
use std::path::Path;

use super::Report;

fn read(path: &Path, report: &mut Report) -> Option<BTreeMap<String, usize>> {
    let source = report.read(path, "补上文案文件 / add the translation file")?;
    let mut lines = BTreeMap::new();
    let mut section = String::new();
    for (index, line) in source.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = format!("{}.", name.trim());
            continue;
        }
        let number = index + 1;
        let Ok(values) = fuyu_plugin::parse_texts(line) else {
            report.error(path, number, "文案格式有误 / invalid translation", "写成 / use key = \"text\"");
            continue;
        };
        for (key, value) in values {
            let key = format!("{section}{key}");
            if lines.insert(key.clone(), number).is_some() {
                report.error(path, number, format!("重复的键 / duplicate key: {key}"), "删除重复项 / remove the duplicate");
            }
            if value.trim().is_empty() {
                report.error(path, number, format!("空文案 / empty text: {key}"), "补上译文 / fill in the text");
            }
        }
    }
    if lines.is_empty() {
        report.error(path, 1, "缺文案 / no translations", "添加一组 [page] 和键值 / add [page] and a translation");
    }
    Some(lines)
}

pub(super) fn check(dir: &Path, report: &mut Report) {
    let zh = dir.join("text/zh.toml");
    let en = dir.join("text/en.toml");
    let (Some(chinese), Some(english)) = (read(&zh, report), read(&en, report)) else { return };
    for (here, other, keys, expected) in [(&zh, &en, &chinese, &english), (&en, &zh, &english, &chinese)] {
        for (key, number) in keys {
            if !expected.contains_key(key) {
                report.error(here, *number, format!("缺少对应译文 / missing translation: {key}"), format!("在 {} 补上 / add {key} there", other.display()));
            }
        }
    }
}
