use std::{path::Path, rc::Rc};

use app_kit::{Lang, Look, Spec, Theme};
use app_shell_core::tray::{IslandNow, TraySettings, TrayStyle};
use app_shell_ui::tray::{TrayCard, TrayState};
use gpui::{AppContext, AsyncApp, BgraImage, QuitMode, px, size};

use crate::{Done, fake::Fake};

const CARDS: [&str; 4] = ["music", "weather", "water", "focus"];

type Set = fn(&mut TrayState);

const STATES: &[(&str, TrayStyle, usize, Set)] = &[
    ("entry", TrayStyle::Entry, 1, |_| {}),
    ("status", TrayStyle::Status, 1, |_| {}),
    ("status-calm", TrayStyle::Status, 0, |_| {}),
    ("compact", TrayStyle::Compact, 1, |_| {}),
    ("entry-cards", TrayStyle::Entry, 4, |_| {}),
    ("entry-no-commands", TrayStyle::Entry, 0, |state| {
        state.commands.clear();
    }),
    ("entry-update", TrayStyle::Entry, 0, |state| {
        state.update = Some("9.2.0".into());
    }),
    ("entry-island-off", TrayStyle::Entry, 0, |state| {
        state.island = IslandNow::Off;
    }),
    ("compact-behind", TrayStyle::Compact, 0, |state| {
        state.island = IslandNow::Behind;
    }),
    ("entry-bare", TrayStyle::Entry, 0, |state| {
        *state = TrayState {
            version: state.version.clone(),
            quiet: state.quiet,
            ..TrayState::default()
        };
    }),
];

fn save(picture: BgraImage, file: &Path) -> Done<()> {
    let size = picture.size();
    let (width, height) = (u32::try_from(size.width.0)?, u32::try_from(size.height.0)?);
    let mut bytes = picture.into_bytes();
    for pixel in bytes.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        let solid = u32::from(pixel[3]);
        for (part, under) in pixel.iter_mut().zip([110_u32, 140, 170]) {
            *part = ((u32::from(*part) * solid + under * (255 - solid)) / 255) as u8;
        }
        pixel[3] = 255;
    }
    let picture = image::RgbaImage::from_raw(width, height, bytes)
        .ok_or("the picture has the wrong length")?;
    Ok(picture.save(file)?)
}

pub async fn all(folder: &Path, cx: &mut AsyncApp) -> Done<()> {
    std::fs::create_dir_all(folder)?;
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        cx.set_quit_mode(QuitMode::Explicit);
    });
    for (lang, look, name) in [
        (Lang::Zh, Look::Dark, "zh-dark"),
        (Lang::En, Look::Light, "en-light"),
    ] {
        for (state, style, cards, set) in STATES {
            let file = folder.join(format!("{name}-{state}.png"));
            let before = cx.update(|cx| cx.windows());
            let card = cx.update(|cx| {
                let spec = Spec {
                    lang,
                    look,
                    ..Spec::default()
                };
                Theme::new(&spec).install(cx);
                let fake = Rc::new(Fake(lang));
                let mut made = fake.state();
                set(&mut made);
                let settings = TraySettings {
                    style: *style,
                    cards: CARDS[..*cards].iter().map(|card| (*card).into()).collect(),
                    ..TraySettings::default()
                };
                cx.new(|cx| {
                    let mut card = TrayCard::new(fake, cx);
                    card.set_state(made, cx);
                    card.set_settings(settings, cx);
                    card.warm(cx);
                    card
                })
            });
            let rest = cx.update(|cx| Theme::of(cx).motion.slow);
            cx.background_executor().timer(rest).await;
            let window = cx.update(|cx| {
                let mut windows = cx.windows().into_iter();
                windows.find(|window| !before.contains(window))
            });
            let window = window.ok_or("the card did not open")?;
            let tall = cx.update(|cx| card.read(cx).size(cx));
            cx.update(|cx| {
                cx.update_window(window, |_, window, _| {
                    window.resize(size(px(tall.width), px(tall.height)));
                })
            })?;
            cx.background_executor().timer(rest).await;
            let picture = cx.update(|cx| {
                cx.update_window(window, |_, window, cx| {
                    for _ in 0..3 {
                        window.refresh();
                        window.draw(cx).clear(cx);
                    }
                    window.render_to_image()
                })
            })??;
            save(picture, &file)?;
            cx.update(|cx| {
                drop(card);
                cx.update_window(window, |_, window, _| window.remove_window())
            })?;
        }
    }
    cx.update(|cx| cx.quit());
    Ok(())
}
