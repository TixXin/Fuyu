use app_kit::{Lang, Theme};
use gpui::AsyncApp;

use crate::{
    Done,
    data::Case,
    scenarios::{RoomPreset, ThemeKind},
    shoot::{close, draw, open, scroll_down, scroll_to_bottom, send_key, tab_to_last},
};

async fn press_tab_index(
    name: &str,
    lang: Lang,
    case: Case,
    tab_steps: usize,
    second_enter: bool,
    cx: &mut AsyncApp,
) -> Done<()> {
    let spec = ThemeKind::Dark.spec(lang, 1.0);
    let opened = open(spec, RoomPreset::Usual, case, cx).await?;
    let wait = cx.update(|cx| {
        let motion = Theme::of(cx).motion;
        motion.press_gap + motion.fast
    });
    cx.update(|cx| {
        for _ in 0..tab_steps {
            send_key(&opened.window, "tab", cx)?;
        }
        send_key(&opened.window, "enter", cx)?;
        draw(&opened.window, cx)
    })?;
    let first = opened.actions.borrow().clone();
    if second_enter {
        cx.background_executor().timer(wait).await;
        cx.update(|cx| {
            send_key(&opened.window, "enter", cx)?;
            draw(&opened.window, cx)
        })?;
        let second = opened.actions.borrow().clone();
        println!("PROBE {name}: first_enter={first:?} second_enter={second:?}");
    } else {
        println!("PROBE {name}: enter={first:?}");
    }
    cx.update(|cx| close(opened.window, cx))
}

async fn press_small_last(
    name: &str,
    lang: Lang,
    theme: ThemeKind,
    scale_pct: u16,
    case: Case,
    stop_at_board: bool,
    second_enter: bool,
    cx: &mut AsyncApp,
) -> Done<()> {
    let spec = theme.spec(lang, f32::from(scale_pct) / 100.0);
    let opened = open(spec, RoomPreset::Small, case, cx).await?;
    let (rest, gap) = cx.update(|cx| {
        let motion = Theme::of(cx).motion;
        (motion.fast, motion.press_gap + motion.fast)
    });
    cx.update(|cx| {
        if stop_at_board {
            scroll_down(&opened.window, RoomPreset::Small, 1, cx)
        } else {
            scroll_to_bottom(&opened.window, RoomPreset::Small, cx)
        }
    })?;
    cx.background_executor().timer(rest).await;
    let tabs = cx.update(|cx| tab_to_last(&opened, stop_at_board, cx))?;
    cx.update(|cx| {
        if !stop_at_board {
            scroll_to_bottom(&opened.window, RoomPreset::Small, cx)?;
        }
        send_key(&opened.window, "enter", cx)?;
        draw(&opened.window, cx)
    })?;
    let first = opened.actions.borrow().clone();
    if second_enter {
        cx.background_executor().timer(gap).await;
        cx.update(|cx| {
            send_key(&opened.window, "enter", cx)?;
            draw(&opened.window, cx)
        })?;
        let second = opened.actions.borrow().clone();
        println!("PROBE {name}: tabs={tabs} first_enter={first:?} second_enter={second:?}");
    } else {
        println!("PROBE {name}: tabs={tabs} enter={first:?}");
    }
    cx.update(|cx| close(opened.window, cx))
}

pub async fn all(cx: &mut AsyncApp) -> Done<()> {
    press_tab_index("empty-zh", Lang::Zh, Case::HelloNew, 5, false, cx).await?;
    press_tab_index("skip-zh", Lang::Zh, Case::HelloNew, 2, false, cx).await?;
    press_tab_index("retry-pending-en", Lang::En, Case::PendingOffline, 2, false, cx).await?;
    press_tab_index("retry-storage-zh", Lang::Zh, Case::StorageError, 1, false, cx).await?;
    press_tab_index("stop-pending-zh", Lang::Zh, Case::PendingOffline, 5, true, cx).await?;
    press_tab_index("details-pending-zh", Lang::Zh, Case::PendingOffline, 1, false, cx).await?;
    press_small_last(
        "small-last-hello-zh",
        Lang::Zh,
        ThemeKind::Dark,
        125,
        Case::HelloNew,
        false,
        false,
        cx,
    )
    .await?;
    press_small_last(
        "small-last-choose-en",
        Lang::En,
        ThemeKind::Light,
        125,
        Case::ChoosePicked,
        false,
        false,
        cx,
    )
    .await?;
    press_small_last(
        "small-last-pending-zh",
        Lang::Zh,
        ThemeKind::HcDark,
        125,
        Case::PendingFailedDetails,
        false,
        true,
        cx,
    )
    .await?;
    press_small_last(
        "small-last-pending-widgets-en",
        Lang::En,
        ThemeKind::HcLight,
        100,
        Case::PendingWithWidgetsSmall,
        true,
        true,
        cx,
    )
    .await?;
    Ok(())
}
