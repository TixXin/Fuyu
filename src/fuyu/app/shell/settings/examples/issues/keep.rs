use std::{path::Path, sync::Arc, time::Duration};

use app_kernel::Preferences;
use app_shell_core::settings::Language;
use app_shell_settings::{AtLogin, FreshSettings, SaveOutcome, SaveTarget, Source};
use futures::future::{Either, select};
use gpui::{AppContext, AsyncApp};

use super::{Case, Done, Sample, Walk, dress, source::Stage};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum During {
    Language,
    DeskLanguage,
    DeskUnchanged,
    Pair,
    Visibility,
    BadLanguage,
    BadVisibility,
    Unrelated,
    Unchanged,
    Both,
    Escape,
    Reopen,
    Closed,
    Replaced,
    Claimed,
    NoDesk,
    ConfirmReopen,
    ConfirmClosed,
    ConfirmReplaced,
    ConfirmClaimed,
    ConfirmChanged,
    LoginUnknown,
    LoginBlocked,
    LoginSame,
    MissingLanguage,
}

impl During {
    fn pause(self) -> Stage {
        match self {
            Self::Visibility | Self::BadVisibility | Self::Unchanged
            | Self::LoginUnknown | Self::LoginBlocked | Self::LoginSame => Stage::Tray,
            Self::ConfirmReopen | Self::ConfirmClosed | Self::ConfirmReplaced
            | Self::ConfirmClaimed | Self::ConfirmChanged => Stage::Confirm,
            _ => Stage::Facts,
        }
    }

    fn right(self) -> bool {
        matches!(self, Self::Visibility | Self::BadLanguage | Self::Unrelated | Self::Both | Self::DeskLanguage)
    }

    fn wide(self) -> bool {
        matches!(self, Self::BadLanguage | Self::Unchanged)
    }

    fn target(self) -> SaveTarget {
        match self {
            Self::LoginUnknown | Self::LoginBlocked | Self::LoginSame => SaveTarget::AtLogin,
            Self::Visibility | Self::BadVisibility | Self::Unchanged => SaveTarget::IslandShown { original: true, proposed: false },
            Self::MissingLanguage => SaveTarget::Language { original: Language::System, proposed: Language::Chinese },
            _ => SaveTarget::Language { original: Language::Chinese, proposed: Language::System },
        }
    }
}

pub struct Review {
    during: During,
    case: Case,
    other: Case,
    stored: Preferences,
}

pub fn cases(folder: &Path, temp: &Path) -> Done<Vec<Review>> {
    use During::*;
    let mut cases = Vec::new();
    for during in [Language, Visibility, BadLanguage, BadVisibility, Unrelated, Unchanged, DeskLanguage, DeskUnchanged, Pair,
        Both, Escape, Reopen, Closed, Replaced, Claimed, NoDesk, ConfirmReopen, ConfirmClosed, ConfirmReplaced,
        ConfirmClaimed, ConfirmChanged, LoginUnknown, LoginBlocked, LoginSame, MissingLanguage]
    {
        let stored = Preferences::open(temp.join(format!("{during:?}.json"))).0;
        if during != MissingLanguage {
            stored.set("language", &app_shell_core::settings::Language::Chinese)?;
        }
        let right = during.right();
        let kept = Preferences::open(temp.join(format!("window-{during:?}.json"))).0;
        kept.set("settings-ground", &if right { "light" } else { "dark" })?;
        kept.set("settings-sidebar", &serde_json::json!({"open": true, "on_right": right}))?;
        let other = Case {
            folder: folder.to_owned(),
            kept: stored.clone(),
            source: Arc::new(Sample::new(stored.clone())),
        };
        let mut source = Sample::new(stored.clone());
        source.strict = during != NoDesk;
        let case = Case { folder: folder.to_owned(), kept, source: Arc::new(source) };
        let log = case.source.save_issues().unwrap();
        let result = if during.target() == SaveTarget::AtLogin { SaveOutcome::NeedsCheck } else { SaveOutcome::NotWritten };
        log.window().begin(during.target()).finish(result);
        if during == Pair {
            log.window().begin(Visibility.target()).finish(SaveOutcome::NotWritten);
        }
        cases.push(Review { during, case, other, stored });
    }
    Ok(cases)
}

async fn start(view: &Walk<'_, FreshSettings>, during: During, cx: &mut AsyncApp) -> Done<std::sync::mpsc::Sender<()>> {
    view.click(if during.wide() && !during.right() { 348. } else { 95. }, 70., 1, cx).await?;
    let tabs = if during.target() == SaveTarget::AtLogin { 3 } else { 4 };
    view.keys(&["tab"; 4][..tabs], cx).await?;
    if during == During::Language {
        view.shot("keep-start", cx).await?;
    }
    view.record("保留前", cx)?;
    let (reached, release) = view.case.source.pause(during.pause());
    view.keys(&["enter", "enter"], cx).await?;
    let limit = cx.background_executor().timer(Duration::from_secs(5));
    if !matches!(select(reached, limit).await, Either::Left((Ok(()), _))) {
        view.shot("missed", cx).await?;
        return Err(format!("{during:?} 没有进入慢读").into());
    }
    Ok(release)
}

pub async fn run(cases: Vec<Review>, cx: &mut AsyncApp) -> Done<()> {
    for Review { case, other, during, stored } in cases {
        println!("===== {during:?} =====");
        dress(during.right(), !during.wide(), cx);
        let view = if matches!(during, During::DeskLanguage | During::DeskUnchanged) {
            let desk = case.source.desk.clone();
            desk.login_ready(Arc::new(super::source::Login(Arc::downgrade(&case.source))));
            case.with_source(600., 420., desk, cx).await?
        } else if during.wide() {
            case.with_source(1600., 1000., case.source.clone(), cx).await?
        } else {
            case.fresh(cx).await?
        };
        let second = match during {
            During::Both => Some(case.fresh(cx).await?),
            During::Language | During::DeskLanguage | During::Pair | During::Visibility
            | During::Unrelated | During::ConfirmChanged => Some(other.fresh(cx).await?),
            _ => None,
        };
        let log = case.source.save_issues().unwrap();
        let before = log.view();
        let id = &before.entries[0].id;
        let release = start(&view, during, cx).await?;
        let mut competing = None;
        let mut claimed = None;
        match during {
            During::Language | During::DeskLanguage | During::Pair | During::ConfirmChanged => {
                let writer = second.as_ref().unwrap();
                other.source.answer.send(true)?;
                writer.click(452., if during.right() { 294. } else { 327. }, 1, cx).await?;
                writer.keys(&["down", "enter"], cx).await?;
            }
            During::Visibility | During::Unrelated => {
                other.source.answer.send(true)?;
                second.as_ref().unwrap().click(532., 168., 1, cx).await?;
            }
            During::BadLanguage | During::BadVisibility => {
                cx.background_spawn(async move {
                    stored.set(if during == During::BadVisibility { "island_off" } else { "language" }, &"bad")
                }).await?;
            }
            During::Both => competing = Some(start(second.as_ref().unwrap(), during, cx).await?),
            During::Escape | During::Reopen | During::ConfirmReopen => {
                view.keys(&["escape"], cx).await?;
                if during != During::Escape {
                    view.click(95., 70., 1, cx).await?;
                }
            }
            During::Closed | During::ConfirmClosed => {
                view.close(cx).await?;
                release.send(())?;
                let reopened = case.fresh(cx).await?;
                let kept = usize::from(log.view().entries.is_empty());
                reopened.record(&format!("{during:?} 确认后 · 保留成功 {kept}"), cx)?;
                reopened.close(cx).await?;
                continue;
            }
            During::Replaced | During::ConfirmReplaced => log.window().begin(during.target()).finish(SaveOutcome::NotWritten),
            During::Claimed | During::ConfirmClaimed => claimed = log.window().claim_retry(&before, id),
            During::LoginUnknown => *case.source.login.lock().unwrap() = None,
            During::LoginBlocked => *case.source.login.lock().unwrap() = Some(AtLogin::Blocked),
            During::Unchanged | During::DeskUnchanged | During::LoginSame | During::NoDesk | During::MissingLanguage => {}
        }
        view.record("外部操作后", cx)?;
        release.send(())?;
        if let Some(resume) = competing {
            resume.send(())?;
        }
        view.frames(6, cx).await?;
        if let Some((_, request)) = claimed {
            request.finish(SaveOutcome::NotWritten);
            view.frames(4, cx).await?;
        }
        let after = log.view();
        let kept = usize::from(after.revision == before.revision + 1 && !after.entries.iter().any(|entry| entry.id == *id));
        view.record(&format!("{during:?} 确认后 · 保留成功 {kept}"), cx)?;
        let name = match during {
            During::Language => "keep-language",
            During::DeskLanguage => "keep-desk",
            During::Pair => "keep-pair",
            During::Visibility => "keep-visibility",
            During::BadLanguage => "keep-bad-language",
            During::BadVisibility => "keep-bad-visibility",
            During::Unrelated => "keep-unrelated",
            During::Unchanged => "keep-unchanged",
            During::LoginBlocked => "keep-login",
            During::LoginUnknown => "keep-login-unread",
            During::ConfirmReopen => "keep-reopened",
            _ => "",
        };
        if !name.is_empty() {
            view.shot(name, cx).await?;
        }
        if let Some(second) = second {
            second.close(cx).await?;
        }
        view.close(cx).await?;
    }
    Ok(())
}
