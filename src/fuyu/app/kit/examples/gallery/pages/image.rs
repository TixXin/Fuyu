use std::{rc::Rc, time::Duration};

use app_kit::{Radius, Size, image::{Decoded, Fit, Frame, Image, Source, Trouble, Wanted, serve_pictures}, stack::Stack};
use gpui::{App, ParentElement, Task, Window};

use super::{State, say, state};

fn picture(width: u32, height: u32, shift: u32) -> Vec<u8> {
    let mut bgra = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let (across, down) = ((x * 255 / width) as u8, (y * 255 / height) as u8);
            let ring = (((x as f32 - width as f32 / 2.0).hypot(y as f32 - height as f32 / 2.0) as u32 + shift) / 12).is_multiple_of(2);
            bgra.extend_from_slice(&[if ring { 220 } else { 140 }, down / 2 + 60, across, 255]);
        }
    }
    bgra
}

pub fn load(wanted: &Wanted) -> Result<Decoded, Trouble> {
    if wanted.key == "dots" {
        let mut bgra = vec![0u8; 256 * 64 * 4];
        for y in 0usize..64 {
            for x in 0usize..256 {
                let center = [48.0, 34.0, 22.0, 16.0][x / 64];
                if ((x % 64) as f32 - 32.0).hypot(y as f32 - center) < 12.0 {
                    let i = (y * 256 + x) * 4;
                    bgra[i..i + 4].copy_from_slice(&[70, 158, 240, 255]);
                }
            }
        }
        let frame = Frame { width: 256, height: 64, bgra, delay: Duration::ZERO };
        return Ok(Decoded { width: 256, height: 64, frames: vec![frame] });
    }
    let (width, height, count) = match wanted.key.as_ref() {
        "gone" => return Err(Trouble::Missing),
        "remote" => return Err(Trouble::Blocked),
        "tall" => (300, 900, 1),
        "moving" => (320, 200, 4),
        _ => (1600, 900, 1),
    };
    let step = wanted.longest.map_or(1.0, |longest| (longest as f32 / width.max(height) as f32).min(1.0));
    let (small, short) = (((width as f32 * step) as u32).max(1), ((height as f32 * step) as u32).max(1));
    let frames = (0..count).map(|at| Frame { width: small, height: short, bgra: picture(small, short, at * 6), delay: Duration::from_millis(160) }).collect();
    Ok(Decoded { width, height, frames })
}

pub fn serve(cx: &mut App) {
    serve_pictures(Rc::new(|wanted, _| if wanted.key == "never" { Task::ready(Err(Trouble::Broken)) } else { Task::ready(load(&wanted)) }), 64 << 20, cx);
}

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    serve(cx);
    let (wide, long, gone) = (say(cx, "桌面截图", "Screenshot"), say(cx, "长图", "Tall picture"), say(cx, "删掉的图", "Deleted picture"));
    let of = |id: &'static str, key: &'static str, name: &gpui::SharedString| Image::new(id, Source::Key(key.into()), name.clone());
    let qr = say(cx, "浮屿主页二维码", "Fuyu home QR code");
    let url = say(cx, "网址图片（离线示例）", "URL image (offline sample)");
    let (a, b, c) = (wide.clone(), wide.clone(), gone);
    vec![
        state("full width, own ratio", move |_, _| of("wide", "shot", &a)),
        state("thumbnails: cover, contain, round, moving", move |_, _| {
            Stack::new("row").across().gap(Size::S).children([
                of("one", "shot", &b).width(48.0).height(48.0).radius(Radius::Small),
                of("two", "tall", &long).width(48.0).height(48.0).fit(Fit::Contain),
                of("three", "shot", &b).width(48.0).height(48.0).radius(Radius::Pill),
                of("four", "moving", &b).height(48.0),
            ])
        }),
        state("URL, QR", move |_, _| {
            Stack::new("sources").across().wrap(true).gap(Size::M).children([
                Image::loaded("online", "https://example.org/photo.png", url.clone(), Rc::new(|wanted, _| Task::ready(load(&wanted)))).width(120.0),
                Image::qr("qr", "https://github.com/TixXin/fuyu", qr.clone()).width(132.0),
            ])
        }),
        state("gone, not loaded", move |_, _| Stack::new("row").across().gap(Size::S).children([of("gone", "gone", &c).width(96.0).ratio(1.6), of("remote", "remote", &c).width(96.0).ratio(1.6)])),
    ]
}
