use app_shell_core::{
    place::Rect,
    taskbar::{Bar, Part},
};
use app_shell_native::{Pixels, Taskbar, TaskbarPart, taskbars};

fn rect(area: Pixels) -> Rect {
    Rect::new(area.left, area.top, area.width(), area.height())
}

fn bar(found: Taskbar) -> Bar {
    let part = |part| match part {
        TaskbarPart::Tray(area) => Part::Tray(rect(area)),
        TaskbarPart::Other(area) => Part::Obstacle(rect(area)),
    };
    Bar {
        id: found.id,
        area: rect(found.area),
        screen: rect(found.screen),
        scale: f64::from(found.scale),
        primary: found.primary,
        covered: found.covered,
        light: found.light,
        parts: found
            .parts
            .map(|parts| parts.into_iter().map(part).collect()),
    }
}

pub fn look() -> Vec<Bar> {
    taskbars().into_iter().map(bar).collect()
}
