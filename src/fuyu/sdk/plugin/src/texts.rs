use std::collections::BTreeMap;

use fuyu_api::SmallMap;

/// 插件的两份文案。文件只用一层 `[段]` 和 `键 = "文字"`。
#[derive(Clone, Copy, Debug)]
pub struct Texts {
    pub zh: &'static str,
    pub en: &'static str,
}

impl Texts {
    pub const NONE: Texts = Texts { zh: "", en: "" };

    pub(crate) fn pick(&self, locale: &str) -> SmallMap<String, String> {
        let source = if locale.starts_with("zh") { self.zh } else { self.en };
        read(source).unwrap_or_default()
    }
}

/// 读一份文案，键写成 `段.键`。认不出的行原样报回去。
pub fn parse_texts(source: &str) -> Result<BTreeMap<String, String>, String> {
    Ok(read(source)?.into_entries().into_iter().collect())
}

fn read(source: &str) -> Result<SmallMap<String, String>, String> {
    let mut texts = SmallMap::default();
    let mut section = String::new();
    for line in source.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let bad = || line.to_owned();
        if let Some(name) = line.strip_prefix('[') {
            section = name.strip_suffix(']').ok_or_else(bad)?.trim().to_owned();
            continue;
        }
        let (key, value) = line.split_once('=').ok_or_else(bad)?;
        let value = quoted(value.trim()).ok_or_else(bad)?;
        let key = key.trim();
        let full = if section.is_empty() { key.to_owned() } else { format!("{section}.{key}") };
        if texts.insert(full, value).is_some() {
            return Err(bad());
        }
    }
    Ok(texts)
}

fn quoted(value: &str) -> Option<String> {
    if let Some(raw) = value.strip_prefix('\'') {
        return raw.strip_suffix('\'').filter(|text| !text.contains('\'')).map(str::to_owned);
    }
    let mut rest = value.strip_prefix('"')?.chars();
    let mut text = String::new();
    loop {
        match rest.next()? {
            '"' => return rest.next().is_none().then_some(text),
            '\\' => text.push(match rest.next()? {
                'n' => '\n',
                't' => '\t',
                '"' => '"',
                '\\' => '\\',
                _ => return None,
            }),
            other => text.push(other),
        }
    }
}
