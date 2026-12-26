use crate::place::Rect;

pub const PER_PLUGIN: usize = 8;
pub const TOTAL: usize = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Unsupported,
    TaskbarBusy,
    PluginLimit,
    TotalLimit,
}

pub fn admit(
    windows: impl Iterator<Item = (bool, bool)>,
    taskbar: bool,
    supported: bool,
    chosen: bool,
) -> Result<(), Refusal> {
    if !supported {
        return Err(Refusal::Unsupported);
    }
    let (mut own, mut total) = (0, 0);
    for (mine, strip) in windows {
        if taskbar && strip {
            return Err(Refusal::TaskbarBusy);
        }
        own += usize::from(mine);
        total += 1;
    }
    if taskbar && !chosen {
        Err(Refusal::TaskbarBusy)
    } else if own >= PER_PLUGIN {
        Err(Refusal::PluginLimit)
    } else if total >= TOTAL {
        Err(Refusal::TotalLimit)
    } else {
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WindowStyle {
    pub normal: bool,
    pub topmost: bool,
    pub click_through: bool,
}

pub fn logical(frame: Rect, scale: f32) -> Rect {
    let length = |value: i32| (value as f32 / scale.max(0.1)).round().max(1.0) as i32;
    Rect::new(frame.left, frame.top, length(frame.width), length(frame.height))
}

pub fn desktop_point((x, y): (i32, i32)) -> (i32, i32) {
    let safe = |v: i32| v.clamp(-1_000_000, 1_000_000);
    (safe(x), safe(y))
}
