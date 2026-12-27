use app_kernel::Preferences;
use app_kit::{form::Value, side_nav::{NavItem, NavSection}};
use serde_json::json;

use super::*;
use crate::{Desk, fresh::SettingsLayout};

const PAUSE: &str = "notices|notices/paused";
const BELL: &str = "notices|notices/quiet_button";
const STYLE: &str = "notices|notices/mode";
const TIME: &str = "notices|notices/panel_seconds";
const PINE: &str = "notices|notices/source/@pine/timer#end";

fn read(saved: serde_json::Value) -> Known {
    let home = tempfile::tempdir().unwrap();
    let kept = Preferences::open(home.path().join("settings.json")).0;
    kept.set("notices", &saved).unwrap();
    Known {
        notices: notices::Snapshot::read(&Desk::new(kept)),
        ..Known::default()
    }
}

fn items(groups: &[NavSection]) -> impl Iterator<Item = &NavItem> {
    groups.iter().flat_map(|group| &group.items).filter(|item| item.id.starts_with("notices|"))
}

#[test]
fn both_languages_and_initials_find_the_control_without_indexing_feedback() {
    let known = read(json!({"paused":true}));
    for lang in LANGS {
        let (mut index, changed) = Index::read(&known, lang, &SettingsLayout::default());
        assert_eq!(items(&changed).map(|row| row.id.as_ref()).collect::<Vec<_>>(), [PAUSE]);
        for (query, first) in [
            ("暂停提醒", PAUSE), ("恢复提醒", PAUSE), ("Pause island alerts", PAUSE),
            ("Resume island alerts", PAUSE), ("zttx", PAUSE), ("单行预览", STYLE),
            ("横幅", STYLE), ("Banner", STYLE), ("自动展开", STYLE),
            ("停留时间", TIME), ("Stay open for", TIME), ("tlsj", TIME),
            ("铃铛", BELL), ("Show the bell", BELL), ("暂停按钮", BELL),
        ] {
            let groups = index.search(query, &known, lang);
            assert_eq!(groups[0].items[0].id, first, "{query}");
            assert_eq!(items(&groups).count(), 1, "{query}");
        }
        for query in ["已暂停。", "Turn this off to resume", "notices/reload", "resolve/"] {
            assert_eq!(items(&index.search(query, &known, lang)).count(), 0);
        }
    }
}

#[test]
fn hidden_seconds_keep_their_own_change_and_route_before_and_after_unrelated_searches() {
    for lang in LANGS {
        for mode in ["banner", "line", "panel"] {
            let known = read(json!({"mode":mode,"panel_seconds":6}));
            let (mut index, changes) = Index::read(&known, lang, &SettingsLayout::default());
            let row = items(&changes).find(|row| row.id == TIME).unwrap();
            let hidden = mode != "panel";
            let key = if hidden { "notices/mode" } else { "notices/panel_seconds" };
            assert_eq!(index.changed_target(TIME), Some(key));
            assert_eq!(row.label.contains(Word::NoticeDurationFirst.text(lang)), hidden);
            assert_eq!(items(&changes).any(|row| row.id == STYLE), mode != "banner");
            let found = index.search("Stay open for", &known, lang);
            assert_eq!(found[0].items[0].label, row.label);
            assert_eq!(index.target(TIME), Some(key));
            index.search("language", &known, lang);
            assert_eq!(index.changed_target(TIME), Some(key));
            let reset = read(json!({"mode":mode,"panel_seconds":8}));
            let changes = Index::read(&reset, lang, &SettingsLayout::default()).1;
            assert!(!items(&changes).any(|row| row.id == TIME));
            assert_eq!(items(&changes).any(|row| row.id == STYLE), mode != "banner");
        }
    }
}

#[test]
fn unread_or_pending_data_keeps_the_page_and_no_fabricated_fields() {
    for known in [Known::default(), read(json!({"mode":"bad-private-detail"}))] {
        let (mut index, changes) = Index::read(&known, Lang::Zh, &SettingsLayout::default());
        assert_eq!(items(&changes).count(), 0);
        for query in ["暂停提醒", "notices/", "bad-private-detail", "重新读取"] {
            assert_eq!(items(&index.search(query, &known, Lang::Zh)).count(), 0);
        }
        let pages = index.search("noticeCenter", &known, Lang::Zh);
        assert!(pages.iter().flat_map(|group| &group.items).any(|row| row.id == "notices"));
    }
}

#[test]
fn translated_sources_match_by_full_id_even_when_the_other_language_is_reordered() {
    let known = Known::default();
    for lang in LANGS {
        let (mut index, _) = Index::read(&known, lang, &SettingsLayout::default());
        let at = index.pages.iter().position(|page| page.id == old::NOTICES).unwrap();
        let pair = LANGS.map(|language| {
            let field = |key: &str, title: &'static str, off| {
                Field::new(format!("notices/source/{key}"), title, Control::Toggle(off)).default(Value::Flag(false))
            };
            let fields = if language == Lang::Zh {
                vec![field("@lake/timer#end", "计时器 · @lake", false), field("@pine/timer#end", "计时器 · @pine", true)]
            } else {
                vec![field("@pine/timer#end", "Pine countdown", true), field("@lake/timer#end", "Lake countdown", false)]
            };
            vec![Section { fields, ..Section::default() }]
        });
        let mut changes = Changes::default();
        index.ordinary_rows(old::NOTICES, at, pair, lang, &mut changes);
        let changes = changes.finish(&index.pages, &index.parents);
        assert_eq!(items(&changes).map(|row| row.id.as_ref()).collect::<Vec<_>>(), [PINE]);
        for query in ["Pine countdown", "计时器 @pine", "@pine/timer#end"] {
            let groups = index.search(query, &known, lang);
            assert_eq!(groups[0].items[0].id, PINE);
            assert_eq!(index.target(PINE), Some("notices/source/@pine/timer#end"));
        }
    }
}
