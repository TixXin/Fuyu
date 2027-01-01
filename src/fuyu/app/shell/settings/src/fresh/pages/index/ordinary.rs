#[cfg(test)]
mod tests;

use std::collections::HashMap;

use app_kit::{
    Lang,
    form::{Control, Field, Section},
};
use gpui::SharedString;

use super::{Changes, Index, Spells, Text, old, searchable};
use crate::{
    Word,
    fresh::{general, known::Known, notices},
    language, startup,
};

const LANGS: [Lang; 2] = [Lang::Zh, Lang::En];

pub(super) struct Names {
    pub(super) field: (&'static str, SharedString),
    name: Text,
    aliases: Vec<Text>,
}

impl Names {
    pub(super) fn rank(&self, weigh: impl Fn(&Text) -> Option<u8>) -> Option<u8> {
        std::iter::once(&self.name).chain(&self.aliases).filter_map(weigh).min()
    }

    fn new(source: &'static str, fields: [&Field; 2], groups: [&SharedString; 2], spells: &Spells) -> Self {
        let [zh, en] = fields;
        let mut terms = vec![zh.key.as_ref(), groups[0].as_ref(), groups[1].as_ref()];
        let mut aliases: Vec<[SharedString; 2]> = Vec::new();
        match (source, zh.key.as_ref()) {
            (old::GENERAL, general::SHOW) => terms.push("显示岛屿 隐藏岛屿 隐藏浮屿 关闭岛 开启岛 后台运行 托盘 show island hide island hide fuyu visibility island_off tray"),
            (old::GENERAL, startup::KEY) => terms.push("开机自启 自动启动 登录启动 启动应用 login startup launch autostart"),
            (old::GENERAL, language::KEY) => terms.push("英文"),
            (old::NOTICES, notices::PAUSED) => {
                for word in [Word::NoticePauseShort, Word::NoticeResume, Word::NoticeResumeShort] {
                    terms.extend(LANGS.map(|lang| word.text(lang)));
                    aliases.push(LANGS.map(|lang| word.shared(lang)));
                }
            }
            (old::NOTICES, notices::BELL) => terms.push("暂停按钮 pause button"),
            (old::NOTICES, notices::MODE) => {
                if let (Control::Select { options, .. }, Control::Select { options: other, .. }) = (&zh.control, &en.control) {
                    for option in options {
                        if let Some(twin) = other.iter().find(|item| item.id == option.id) {
                            terms.extend([option.label.as_ref(), twin.label.as_ref()]);
                            aliases.push([option.label.clone(), twin.label.clone()]);
                        }
                    }
                }
            }
            (old::NOTICES, key) if let Some(id) = key.strip_prefix(notices::SOURCE).or_else(|| key.strip_prefix(notices::FORM)) => {
                aliases.push([id.to_owned().into(), SharedString::default()]);
            }
            _ => {}
        }
        Self {
            field: (source, zh.key.clone()),
            name: Text::new(&zh.title, &en.title, &[&terms.join(" ")], spells),
            aliases: aliases.iter().map(|[zh, en]| Text::new(zh, en, &[], spells)).collect(),
        }
    }
}

pub(super) fn sections(source: &str, known: &Known) -> Option<[Vec<Section>; 2]> {
    match source {
        old::GENERAL => Some(LANGS.map(|lang| general::sections(known, lang))),
        old::NOTICES => Some(LANGS.map(|lang| known.notices.index_sections(lang))),
        _ => None,
    }
}

impl Index {
    pub(super) fn ordinary_rows(
        &mut self, source: &'static str, at: usize, [zh, en]: [Vec<Section>; 2], lang: Lang, changes: &mut Changes,
    ) {
        let (shown, translations) = if lang == Lang::Zh { (zh, en) } else { (en, zh) };
        let by_key: HashMap<_, _> = translations.iter().flat_map(|section| {
            section.fields.iter().filter(|field| searchable(field))
                .map(|field| (&field.key, (field, &section.title)))
        }).collect();
        for section in shown {
            for field in section.fields.into_iter().filter(searchable) {
                let (twin, group) = by_key.get(&field.key).copied().unwrap_or((&field, &section.title));
                let names = match lang {
                    Lang::Zh => Names::new(source, [&field, twin], [&section.title, group], &self.spells),
                    Lang::En => Names::new(source, [twin, &field], [group, &section.title], &self.spells),
                };
                let mut hint = SharedString::default();
                if source == old::NOTICES && field.key == notices::SECONDS && !field.blocked.is_empty() {
                    let id = format!("{}|{}", self.pages[at].id, field.key);
                    self.prerequisites.insert(id.into(), notices::MODE.into());
                    hint = field.blocked.clone();
                }
                self.add_row(source, at, field, section.title.clone(), hint, changes);
                self.ordinary.push(names);
            }
        }
    }
}
