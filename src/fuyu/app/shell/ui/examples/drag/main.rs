use std::{path::Path, rc::Rc};

use app_kit::{
    Assets, Lang, Look, Size, Spec, Theme, Tone,
    button::{Button, ButtonStyle},
    icon::IconSource,
    install,
    stack::Stack,
    text::Text,
};
use app_shell_core::{
    arbiter::{
        desk::{Desk, Wishes},
        lane::Lane,
    },
    bar::lanes::Side,
    open::session::OpenedBy,
    place::Position,
    settings::IslandSettings,
};
use app_shell_native::{Pixels as Area, Screen};
use app_shell_ui::{Deed, Ground, Host, Island, PageEntry, Room, Standing, TrailEntry};
use gpui::{
    AnyElement, App, AppContext, Application, AsyncApp, Bounds, IntoElement, ParentElement, Pixels,
    QuitMode, SharedString, Window, WindowBackgroundAppearance, WindowBounds, WindowHandle,
    WindowOptions, div, point, px, size,
};

type Done<T> = Result<T, Box<dyn std::error::Error>>;

const WIDTH: i32 = 1200;
const HEIGHT: i32 = 760;
const TASKBAR: i32 = 40;
const HALF_STAGE: i32 = 410;

const STATES: &[(&str, (i32, i32), bool)] = &[
    ("top-aside", (330, 0), false),
    ("pill", (400, 260), false),
    ("pill-open", (520, 60), true),
    ("corner", (1060, 690), false),
    ("corner-open", (1060, 690), true),
];

struct Fake {
    lang: Lang,
    position: Position,
}

impl Fake {
    fn say(&self, zh: &'static str, en: &'static str) -> SharedString {
        match self.lang {
            Lang::Zh => zh.into(),
            Lang::En => en.into(),
        }
    }

    fn pages(&self) -> Vec<PageEntry> {
        let entry = |key: &'static str, title: SharedString, icon: &'static str| PageEntry {
            key: key.into(),
            plugin: key.into(),
            title,
            icon: IconSource::Name(icon.into()),
            rank: None,
            height: Some(320.0),
            takes_files: false,
            standing: Standing::Ready,
        };
        vec![
            entry("timer", self.say("专注", "Focus"), "timer"),
            entry("mail", self.say("邮件", "Mail"), "mail"),
        ]
    }

    fn trail(&self) -> Vec<TrailEntry> {
        let entry = |key: &'static str, text: &'static str, side| TrailEntry {
            key: key.into(),
            plugin: key.into(),
            name: key.into(),
            icon: Some(IconSource::Name(key.into())),
            text: text.into(),
            sung: None,
            time: None,
            progress: None,
            tone: Tone::Plain,
            lane: Lane::Ongoing,
            side,
            center: false,
            rank: 0,
            page: Some(key.into()),
        };
        vec![
            entry("timer", "12:40", Side::Left),
            entry("mail", "3", Side::Right),
        ]
    }
}

impl Host for Fake {
    fn utc_offset_minutes(&self) -> i32 {
        480
    }

    fn page(
        &self,
        _: &PageEntry,
        _: gpui::Size<Pixels>,
        _: &mut Window,
        _: &mut App,
    ) -> AnyElement {
        let words = self.say(
            "拖到哪儿就停在哪儿，展开时不会跑出屏幕。",
            "It stays where you drop it, and opens inside the screen.",
        );
        Stack::new("page")
            .gap(Size::L)
            .child(Text::plain("words", words))
            .child(
                Button::new("start", self.say("开始", "Start"))
                    .icon("play")
                    .style(ButtonStyle::Primary),
            )
            .into_any_element()
    }

    fn banner(&self, _: &str, _: &str, _: &mut Window, _: &mut App) -> AnyElement {
        div().into_any_element()
    }

    fn told(&self, _: Deed, _: &mut App) {}

    fn position_kept(&self, _: &App) -> Option<Position> {
        Some(self.position)
    }
}

fn ground() -> Ground {
    let screen = Screen {
        id: "picture".to_owned(),
        area: Area::new(0, 0, WIDTH, HEIGHT + TASKBAR),
        work: Area::new(0, 0, WIDTH, HEIGHT),
        scale: 1.0,
        primary: true,
        notch: None,
    };
    Ground {
        screens: Rc::new(move || vec![screen.clone()]),
        cursor: Rc::new(|| None),
    }
}

fn hidden() -> WindowOptions {
    let bounds = Bounds::new(
        point(px(0.0), px(0.0)),
        size(px(WIDTH as f32), px(HEIGHT as f32)),
    );
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        show: false,
        focus: false,
        window_background: WindowBackgroundAppearance::Transparent,
        ..WindowOptions::default()
    }
}

fn save(picture: gpui::BgraImage, file: &Path) -> Done<()> {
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

fn draw(island: &WindowHandle<Island>, cx: &mut App) -> Done<()> {
    cx.update_window((*island).into(), |_, window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    })?;
    Ok(())
}

async fn shoot(folder: &Path, cx: &mut AsyncApp) -> Done<()> {
    std::fs::create_dir_all(folder)?;
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        cx.set_quit_mode(QuitMode::Explicit);
    });
    for (lang, look, name) in [
        (Lang::Zh, Look::Dark, "zh-dark"),
        (Lang::En, Look::Light, "en-light"),
    ] {
        for (state, (middle, top), open) in STATES {
            let opening = cx.update(|cx| {
                let spec = Spec {
                    lang,
                    look,
                    ..Spec::default()
                };
                Theme::new(&spec).install(cx);
                let position = Position::at(middle - HALF_STAGE, *top);
                let fake = Rc::new(Fake { lang, position });
                cx.open_window(hidden(), move |window, cx| {
                    cx.new(|cx| {
                        let desk = Desk::new(Wishes::default(), []);
                        let room = Room {
                            width: f64::from(WIDTH),
                            height: f64::from(HEIGHT),
                        };
                        let settings = IslandSettings::default();
                        let mut island = Island::new(fake.clone(), settings, desk, room);
                        island.set_ground(ground(), cx);
                        island.set_pages(fake.pages(), cx);
                        island.set_trail(fake.trail(), cx);
                        if *open {
                            island.unfold(OpenedBy::Click, window, cx);
                        }
                        island
                    })
                })
            });
            let rest = cx.update(|cx| Theme::of(cx).motion.slow);
            let island = opening.await?;
            for _ in 0..4 {
                cx.update(|cx| draw(&island, cx))?;
                cx.background_executor().timer(rest).await;
            }
            let file = folder.join(format!("{name}-{state}.png"));
            cx.update(|cx| {
                draw(&island, cx)?;
                let picture = island.update(cx, |_, window, _| window.render_to_image())??;
                save(picture, &file)?;
                island.update(cx, |_, window, _| window.remove_window())?;
                Done::Ok(())
            })?;
        }
    }
    cx.update(|cx| cx.quit());
    Ok(())
}

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let platform = gpui_platform::current_platform(false);
    Application::with_platform(platform)
        .with_assets(Assets)
        .run(move |cx: &mut App| {
            install(Theme::new(&Spec::default()), cx);
            cx.spawn(async move |cx| {
                let done = match words.as_slice() {
                    [first, folder] if first == "--shoot" => shoot(folder.as_ref(), cx).await,
                    _ => Err("use --shoot <folder>".into()),
                };
                if let Err(error) = done {
                    eprintln!("{error}");
                    std::process::exit(1);
                }
            })
            .detach();
        });
}
