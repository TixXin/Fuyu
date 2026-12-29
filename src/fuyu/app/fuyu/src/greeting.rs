use app_kit::{Tone, button::ButtonStyle, icon::IconSource};
use app_shell_core::arbiter::{
    attention::Cause,
    banner::{Banner, Button, LONGEST_MS},
    lane::Lane,
};
use app_shell_settings::{Level, News, Reopen, Safe, Stage};
use app_shell_ui::{HoverButton, HoverEntry, Notice, UpdateCue};

use crate::{
    app::Event,
    backup,
    revival::Mood,
    ring::FUYU,
    update::Said,
    words::{Lang, Word},
};

const ID: &str = "mood";
const USUAL: &str = "usual";
const LOOK: &str = "look";
const UPDATE: &str = "update";
const INSTALL: &str = "install:";
const DETAILS: &str = "details:";
const REOPENED_MS: f64 = 8_000.0;

pub const UPDATE_HOVER_KEY: &str = "fuyu#update";

fn safely(safe: Safe) -> (Word, Option<Word>) {
    let title = match safe.level {
        Level::Official => Word::SafeOfficial,
        Level::Nothing => Word::SafeNothing,
    };
    (title, safe.crashed.then_some(Word::SafeCrashed))
}

pub fn greeting(mood: Mood, lang: Lang, at: f64) -> Option<Notice> {
    let button = |action: &str, word: Word| Button { action: action.to_owned(), label: word.text(lang).to_owned(), ..Button::default() };
    let (title, body, buttons, lasts) = match mood {
        Mood::Usual => return None,
        Mood::Reopened => (Word::Reopened, None, Vec::new(), REOPENED_MS),
        Mood::Safe(safe) => {
            let (title, body) = safely(safe);
            (title, body, vec![button(USUAL, Word::OpenNormally), button(LOOK, Word::WhatHappened)], LONGEST_MS)
        }
    };
    let banner = Banner {
        plugin: FUYU.to_owned(),
        id: ID.to_owned(),
        cause: Cause::UserEvent { at },
        title: title.text(lang).to_owned(),
        body: body.map(|body| body.text(lang).to_owned()).unwrap_or_default(),
        buttons,
        lasts_ms: Some(lasts),
        ..Banner::default()
    };
    Some(Notice { banner, ..Notice::default() })
}

pub fn about_backup(said: backup::Said, lang: Lang, at: f64) -> Notice {
    let banner = Banner {
        plugin: FUYU.to_owned(),
        id: format!("backup {:?}", said.title),
        cause: Cause::UserEvent { at },
        title: said.title.text(lang).to_owned(),
        body: said.body.map(|body| body.text(lang).to_owned()).unwrap_or_default(),
        lasts_ms: Some(LONGEST_MS),
        ..Banner::default()
    };
    Notice { banner, ..Notice::default() }
}

pub fn about_update(said: &Said, summary: &str, lang: Lang, at: f64) -> Option<Notice> {
    let (title, body, version) = match said {
        Said::Ready(version) => (Word::UpdateReady, Some(Word::UpdateReadyHow), version.as_str()),
        Said::Portable(version) => (Word::UpdateFound, Some(Word::UpdateByHand), version.as_str()),
        Said::NotUpdated(version) => (Word::NotUpdated, Some(Word::StillTheOld), version.as_str()),
        Said::PutBack(version, _) => (Word::NotUpdated, Some(Word::DataPutBack), version.as_str()),
        Said::DataStays(version) => (Word::NotUpdated, Some(Word::DataNotPutBack), version.as_str()),
        Said::NoBackup(version, 0) => (Word::NotUpdated, Some(Word::NoBackupFirst), version.as_str()),
        Said::NoBackup(version, _) => (Word::NotUpdated, Some(Word::NoRoomToBackUp), version.as_str()),
        Said::Latest => (Word::UpToDate, None, ""),
        Said::NotChecked => (Word::NotChecked, Some(Word::SeeLog), ""),
        Said::NotStarted => (Word::NotStarted, Some(Word::SeeLog), ""),
        Said::Moved | Said::Leaving => return None,
    };
    let button = |action: &str, word: Word| Button { action: action.to_owned(), label: word.text(lang).to_owned(), ..Button::default() };
    let buttons = match said {
        Said::Ready(_) => vec![
            button(&format!("{DETAILS}{version}"), Word::UpdateDetails),
            button(&format!("{INSTALL}{version}"), Word::UpdateNow),
        ],
        Said::Portable(_) => vec![
            button(&format!("{DETAILS}{version}"), Word::UpdateDetails),
            button(&format!("{INSTALL}{version}"), Word::OpenDownload),
        ],
        _ => Vec::new(),
    };
    let body_text = match said {
        Said::Ready(_) | Said::Portable(_) if !summary.is_empty() => summary.to_owned(),
        _ => body
            .map(|body| match said {
                Said::PutBack(_, aside) => body.text(lang).replacen("{}", aside, 1),
                Said::NoBackup(_, short) => body.text(lang).replacen("{}", &short.to_string(), 1),
                _ => body.text(lang).to_owned(),
            })
            .unwrap_or_default(),
    };
    let banner = Banner {
        plugin: FUYU.to_owned(),
        id: UPDATE.to_owned(),
        cause: Cause::UserEvent { at },
        title: title.text(lang).replacen("{}", version, 1),
        body: body_text,
        buttons,
        lasts_ms: Some(LONGEST_MS),
        ..Banner::default()
    };
    Some(Notice { banner, ..Notice::default() })
}

pub fn update_cue(news: &News, lang: Lang) -> Option<UpdateCue> {
    if news.snoozed {
        return None;
    }
    match &news.stage {
        Stage::Ready(version) if news.skipped.as_deref() != Some(version.as_str()) => Some(UpdateCue {
            version: version.clone().into(),
            tone: Tone::Accent,
            icon: "arrow-up",
            label: Word::UpdateReady.text(lang).replacen("{}", version, 1).into(),
        }),
        Stage::Portable(version) if news.skipped.as_deref() != Some(version.as_str()) => Some(UpdateCue {
            version: version.clone().into(),
            tone: Tone::Accent,
            icon: "arrow-up",
            label: Word::UpdateFound.text(lang).replacen("{}", version, 1).into(),
        }),
        Stage::Downloading(version) => Some(UpdateCue {
            version: version.clone().into(),
            tone: Tone::Info,
            icon: "download",
            label: Word::Downloading.text(lang).replacen("{}", version, 1).into(),
        }),
        _ => news.undone.as_ref().map(|undone| UpdateCue {
            version: undone.version.clone().into(),
            tone: Tone::Warn,
            icon: "rotate-ccw",
            label: Word::NotUpdated.text(lang).replacen("{}", &undone.version, 1).into(),
        }),
    }
}

pub fn update_hover(news: &News, lang: Lang) -> Option<HoverEntry> {
    if news.snoozed {
        return None;
    }
    let kit_lang = lang.kit();
    let summary = news.changelog.summary_line(kit_lang);
    let btn = |action: String, word: Word, style: ButtonStyle, tone: Tone| HoverButton {
        action,
        label: word.text(lang).into(),
        name: word.text(lang).into(),
        style,
        tone,
        ..HoverButton::default()
    };
    let (title, badge, body, icon, tone, buttons) = match &news.stage {
        Stage::Ready(version) if news.skipped.as_deref() != Some(version.as_str()) => {
            let body = if summary.is_empty() { Word::UpdateReadyHow.text(lang).to_owned() } else { summary };
            (
                Word::UpdatePeekReady.text(lang).into(),
                format!("v{version}").into(),
                body.into(),
                "arrow-up",
                Tone::Accent,
                vec![
                    btn(format!("{DETAILS}{version}"), Word::UpdatePeekNotes, ButtonStyle::Plain, Tone::Plain),
                    btn(format!("{INSTALL}{version}"), Word::UpdatePeekRestart, ButtonStyle::Primary, Tone::Accent),
                ],
            )
        }
        Stage::Portable(version) if news.skipped.as_deref() != Some(version.as_str()) => {
            let body = if summary.is_empty() { Word::UpdateByHand.text(lang).to_owned() } else { summary };
            (
                Word::UpdatePeekPortable.text(lang).into(),
                format!("v{version}").into(),
                body.into(),
                "arrow-up",
                Tone::Accent,
                vec![
                    btn(format!("{DETAILS}{version}"), Word::UpdatePeekNotes, ButtonStyle::Plain, Tone::Plain),
                    btn(format!("{INSTALL}{version}"), Word::OpenDownload, ButtonStyle::Primary, Tone::Accent),
                ],
            )
        }
        Stage::Downloading(version) => {
            let badge = news.progress.map(|p| format!("{p}%")).unwrap_or_else(|| format!("v{version}"));
            (
                Word::UpdatePeekDownloading.text(lang).into(),
                badge.into(),
                Word::UpdatePeekDownloadingBody.text(lang).replacen("{}", version, 1).into(),
                "download",
                Tone::Info,
                vec![btn(format!("{DETAILS}{version}"), Word::UpdatePeekNotes, ButtonStyle::Plain, Tone::Plain)],
            )
        }
        _ => {
            let undone = news.undone.as_ref()?;
            (
                Word::UpdatePeekFailed.text(lang).into(),
                Word::UpdatePeekRolledBack.text(lang).into(),
                Word::UpdatePeekFailedBody.text(lang).into(),
                "rotate-ccw",
                Tone::Warn,
                vec![btn(format!("{DETAILS}{}", undone.version), Word::UpdatePeekReason, ButtonStyle::Plain, Tone::Warn)],
            )
        }
    };
    Some(HoverEntry {
        key: UPDATE_HOVER_KEY.into(),
        plugin: FUYU.into(),
        title,
        body,
        badge,
        icon: Some(IconSource::Name(icon.into())),
        tone,
        lane: Lane::Ambient,
        buttons,
        has_action: true,
        ..HoverEntry::default()
    })
}

pub fn hover_pressed(action: Option<&str>) -> Event {
    if let Some(version) = action.and_then(|act| act.strip_prefix(INSTALL)) {
        Event::UpdatePicked(version.to_owned())
    } else {
        Event::OpenUpdateDialog
    }
}

pub fn pressed(id: &str, action: &str) -> Option<Event> {
    match (id, action) {
        (ID, USUAL) => Some(Event::Reopen(Reopen::Usual)),
        (ID, LOOK) => Some(Event::Trouble),
        (UPDATE, action) if action.starts_with(DETAILS) => Some(Event::OpenUpdateDialog),
        (UPDATE, action) => action.strip_prefix(INSTALL).map(|version| Event::UpdatePicked(version.to_owned())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use app_shell_core::arbiter::limits::{BODY_MAX, BUTTON_MAX, BUTTONS_MAX, TITLE_MAX};

    use super::*;

    fn safe(level: Level, crashed: bool) -> Mood {
        Mood::Safe(Safe { level, crashed })
    }

    #[test]
    fn safe_mode_says_what_is_off_and_offers_two_ways_on() {
        for lang in [Lang::Zh, Lang::En] {
            for (mood, title) in [(safe(Level::Official, true), Word::SafeOfficial), (safe(Level::Nothing, true), Word::SafeNothing)] {
                let banner = greeting(mood, lang, 0.0).unwrap().banner;
                assert_eq!((banner.title.as_str(), banner.body.as_str()), (title.text(lang), Word::SafeCrashed.text(lang)));
                assert!(banner.title.chars().count() <= TITLE_MAX && banner.body.chars().count() <= BODY_MAX);
                assert!(banner.buttons.len() <= BUTTONS_MAX);
                assert!(banner.buttons.iter().all(|button| button.label.chars().count() <= BUTTON_MAX));
                let told: Vec<_> = banner.buttons.iter().map(|button| pressed(&banner.id, &button.action)).collect();
                assert!(matches!(told.as_slice(), [Some(Event::Reopen(Reopen::Usual)), Some(Event::Trouble)]));
            }
        }
    }

    #[test]
    fn asked_for_safe_mode_gives_no_crash_as_the_reason() {
        assert_eq!(greeting(safe(Level::Official, false), Lang::En, 0.0).unwrap().banner.body, "");
    }

    #[test]
    fn what_is_said_about_a_backup_fits_on_the_card() {
        for lang in [Lang::Zh, Lang::En] {
            for title in [Word::Restored, Word::NotRestored, Word::NotBackedUp, Word::Moved, Word::NotMoved] {
                let banner = about_backup(backup::Said { title, body: Some(Word::FolderWillNotDo) }, lang, 0.0).banner;
                assert!(banner.title.chars().count() <= TITLE_MAX && banner.body.chars().count() <= BODY_MAX);
                assert!(pressed(&banner.id, USUAL).is_none());
            }
        }
    }

    #[test]
    fn a_usual_start_says_nothing_and_one_crash_asks_nothing() {
        assert!(greeting(Mood::Usual, Lang::En, 0.0).is_none());
        assert!(greeting(Mood::Reopened, Lang::En, 0.0).unwrap().banner.buttons.is_empty());
        assert!(pressed("other", USUAL).is_none() && pressed(ID, "other").is_none());
    }

    #[test]
    fn ready_update_banner_has_details_and_install_buttons_within_limits() {
        for lang in [Lang::Zh, Lang::En] {
            let banner = about_update(&Said::Ready("0.6.0".into()), "3 new · 2 fixed", lang, 0.0).unwrap().banner;
            assert!(banner.title.chars().count() <= TITLE_MAX && banner.body.chars().count() <= BODY_MAX);
            assert_eq!(banner.buttons.len(), 2);
            assert!(banner.buttons.iter().all(|b| b.label.chars().count() <= BUTTON_MAX));
            assert!(matches!(pressed(&banner.id, &banner.buttons[0].action), Some(Event::OpenUpdateDialog)));
            assert!(matches!(pressed(&banner.id, &banner.buttons[1].action), Some(Event::UpdatePicked(_))));
        }
    }
}
