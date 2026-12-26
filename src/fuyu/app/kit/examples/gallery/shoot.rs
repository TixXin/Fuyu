use std::{path::{Path, PathBuf}, rc::Rc, time::Duration};

use app_kit::{Lang, Look, Size, Skin, Spec, Theme, Tone, scope, stack::Stack, stage, text::Text, unit};
use gpui::{App, AppContext, AsyncApp, Bounds, Context, InteractiveElement, IntoElement, Keystroke, ParentElement, QuitMode, Render, Styled, Task, Window, WindowBounds, WindowHandle, WindowOptions, div, point, px, size};

use crate::{Done, pages::{ALL, Page, State}};

const TALL: f32 = 1240.0;
const GAP: f32 = 16.0;
const REST: Duration = Duration::from_millis(30);

struct Column {
    theme: Rc<Theme>,
    width: f32,
    states: Vec<State>,
}

struct Sheet {
    columns: Vec<Column>,
}

fn columns(contrast: bool) -> [(Spec, f32); 4] {
    let of = |look, skin, lang, width, font_scale| (Spec { look, skin, lang, font_scale, contrast, ..Spec::default() }, width);
    [of(Look::Dark, Skin::Default, Lang::Zh, 380.0, 1.0), of(Look::Light, Skin::Default, Lang::En, 380.0, 1.0), of(Look::Dark, Skin::Onyx, Lang::En, 240.0, 1.0), of(Look::Light, Skin::Onyx, Lang::Zh, 240.0, 1.25)]
}

impl Render for Sheet {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().flex().children(self.columns.iter().enumerate().map(|(at, column)| {
            let states = Stack::new("states").gap(Size::Xl).children(column.states.iter().enumerate().map(|(at, one)| {
                let theme = Rc::clone(&column.theme);
                Stack::new(("state", at)).gap(Size::S).child(Text::plain("name", one.name).size(Size::Xs).paint(Tone::Dim)).child(scope(theme, div().w_full().child(Drawn(Rc::clone(&one.draw)))))
            }));
            let ground = column.theme.colors.base;
            div().id(("column", at)).w(unit(column.width + GAP * 2.0)).h_full().flex_none().bg(ground).child(stage(Rc::clone(&column.theme), div().p(unit(GAP)).child(states)))
        }))
    }
}

#[derive(IntoElement)]
pub struct Drawn(pub app_kit::Draw);

impl gpui::RenderOnce for Drawn {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        (self.0)(window, cx)
    }
}

fn open(page: &Page, contrast: bool, cx: &mut App) -> Task<gpui::Result<WindowHandle<Sheet>>> {
    let width: f32 = columns(contrast).iter().map(|(_, width)| width + GAP * 2.0).sum();
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(px(0.0), px(0.0)), size(px(width), px(TALL))))),
        titlebar: None,
        show: false,
        focus: false,
        ..WindowOptions::default()
    };
    let states = page.states;
    cx.open_window(options, move |window, cx| {
        let columns = columns(contrast)
            .into_iter()
            .map(|(spec, width)| {
                let theme = Theme::new(&spec);
                theme.clone().install(cx);
                Column { theme: Rc::new(theme), width, states: states(window, cx) }
            })
            .collect();
        cx.new(|_| Sheet { columns })
    })
}

fn save(sheet: &WindowHandle<Sheet>, file: &Path, cx: &mut App) -> Done<()> {
    let picture = sheet.update(cx, |_, window, _| window.render_to_image())??;
    let size = picture.size();
    let (width, height) = (u32::try_from(size.width.0)?, u32::try_from(size.height.0)?);
    let mut bytes = picture.into_bytes();
    for pixel in bytes.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let row = width as usize * 4;
    let ground = bytes.split_off(bytes.len() - row);
    let used = bytes.chunks_exact(row).rposition(|line| line != ground).unwrap_or(0) + 24;
    let height = u32::try_from(used)?.min(height - 1);
    bytes.truncate(height as usize * row);
    let picture = image::RgbaImage::from_raw(width, height, bytes).ok_or("the picture has the wrong length")?;
    Ok(picture.save(file)?)
}

fn settle(sheet: &WindowHandle<Sheet>, cx: &mut App) -> Done<()> {
    cx.update_window((*sheet).into(), |_, window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    })?;
    Ok(())
}

async fn shoot(page: &Page, contrast: bool, file: &Path, cx: &mut AsyncApp) -> Done<()> {
    let opening = cx.update(|cx| open(page, contrast, cx));
    let sheet = opening.await?;
    for _ in 0..5 {
        cx.update(|cx| settle(&sheet, cx))?;
        cx.background_executor().timer(REST).await;
    }
    for key in page.keys {
        let keystroke = Keystroke::parse(key)?;
        cx.update(|cx| cx.update_window(sheet.into(), |_, window, cx| window.dispatch_keystroke(keystroke, cx)))?;
        cx.update(|cx| settle(&sheet, cx))?;
        cx.background_executor().timer(REST).await;
    }
    cx.update(|cx| {
        settle(&sheet, cx)?;
        save(&sheet, file, cx)?;
        sheet.update(cx, |_, window, _| window.remove_window())?;
        Ok(())
    })
}

pub async fn all(words: &[String], contrast: bool, cx: &mut AsyncApp) -> Done<()> {
    let (folder, wanted) = words.split_first().ok_or("say where the pictures go: gallery --shoot <folder> [component…]")?;
    let folder = PathBuf::from(folder);
    std::fs::create_dir_all(&folder)?;
    let pages: Vec<_> = ALL.iter().filter(|page| wanted.is_empty() || wanted.iter().any(|word| word == page.name)).collect();
    if pages.is_empty() {
        return Err(format!("no component is called {}", wanted.join(", ")).into());
    }
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        cx.set_quit_mode(QuitMode::Explicit);
    });
    for page in pages {
        shoot(page, contrast, &folder.join(format!("{}.png", page.name)), cx).await?;
        println!("{}", page.name);
    }
    cx.update(|cx| cx.quit());
    Ok(())
}
