use std::time::{Duration, Instant};

use app_kit::{
    image_annotate::{Picture, Tool},
    screen_pick::{PickEvent, PickScreen, PickSpec, PickWindow},
};
use app_shell_core::place::Rect;
use app_shell_native::{Screen, Spot, cursor, nearest, screens};
use app_shell_ui::{CoverScreen, Covers, CoversEvent};
use gpui::AsyncApp;

use crate::Done;

const OPEN_FOR: Duration = Duration::from_secs(12);

fn painted(screen: &Screen) -> Option<Picture> {
    let (width, height) = (screen.area.width() as u32, screen.area.height() as u32);
    let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..height {
        for x in 0..width {
            let light = if (x / 80 + y / 80) % 2 == 0 { 40 } else { 0 };
            let edge = x == 0 || y == 0 || x + 1 == width || y + 1 == height;
            let pixel = if edge {
                [255, 0, 0, 255]
            } else {
                [
                    (x * 160 / width) as u8 + light,
                    (y * 160 / height) as u8 + light,
                    120,
                    255,
                ]
            };
            rgba.extend_from_slice(&pixel);
        }
    }
    Picture::new(width, height, rgba)
}

pub async fn open(cx: &mut AsyncApp) -> Done<()> {
    let found = screens();
    let pointed = cursor().and_then(|at| nearest(&found, Spot::At(at)).map(|at| at.id.clone()));
    let shots: Vec<_> = (1..)
        .zip(&found)
        .filter_map(|(id, screen)| {
            let shot = PickScreen {
                id,
                picture: painted(screen)?,
                scale: screen.scale,
                windows: Vec::<PickWindow>::new(),
                chosen: None,
                under_pointer: pointed.as_ref() == Some(&screen.id),
            };
            let at = screen.area;
            let area = Rect::new(at.left, at.top, at.width(), at.height());
            Some(CoverScreen { area, shot })
        })
        .collect();
    let spec = PickSpec {
        guides: true,
        hints: true,
        tools: vec![Tool::Rect, Tool::Arrow, Tool::Text],
        ..PickSpec::default()
    };
    println!("{} screens", shots.len());
    let from = Instant::now();
    let covers = cx.update(|cx| Covers::open(spec, shots, cx));
    let _told = cx.update(|cx| {
        cx.subscribe(&covers, move |covers, event: &CoversEvent, cx| {
            let after = from.elapsed().as_millis();
            match event {
                CoversEvent::Picked(PickEvent::Done(picked)) => {
                    println!("{after} ms: done on {} {:?}", picked.screen, picked.area);
                    covers.update(cx, |covers, cx| covers.close(cx).detach());
                }
                CoversEvent::Picked(PickEvent::Cancelled) => println!("{after} ms: cancelled"),
                CoversEvent::Picked(_) => println!("{after} ms: something else"),
                told => println!("{after} ms: {told:?}"),
            }
        })
    });
    cx.background_executor().timer(OPEN_FOR).await;
    let given_back = covers.update(cx, Covers::close).await;
    println!("closed: {given_back}");
    cx.update(|cx| cx.quit());
    Ok(())
}
