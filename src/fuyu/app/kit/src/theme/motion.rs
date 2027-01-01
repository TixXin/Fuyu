use std::time::Duration;

use gpui::{Animation, SpringConfig};

use super::openings::Openings;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    pub fast: Duration,
    pub base: Duration,
    pub medium: Duration,
    pub slide: Duration,
    pub travel: Duration,
    pub slow: Duration,
    pub spin: Duration,
    pub blink: Duration,
    pub tooltip: Duration,
    pub confirm: Duration,
    pub rest: Duration,
    pub settle: Duration,
    pub typing: Duration,
    pub press_gap: Duration,
    pub hold: Duration,
    pub discard: Duration,
    pub quiet: Duration,
    pub frame: Duration,
    pub echo: Duration,
    pub same_press: Duration,
    pub farewell: Duration,
    pub sink: Duration,
    pub encore: Duration,
    pub interlude: Duration,
    pub openings: Openings,
}

impl Motion {
    pub const TRAVEL: [f32; 4] = [0.65, 0.05, 0.36, 1.0];

    pub const STANDARD: Self = Self {
        fast: Duration::from_millis(120),
        base: Duration::from_millis(160),
        medium: Duration::from_millis(240),
        slide: Duration::from_millis(300),
        travel: Duration::from_millis(460),
        slow: Duration::from_millis(420),
        spin: Duration::from_millis(900),
        blink: Duration::from_millis(1600),
        tooltip: Duration::from_millis(500),
        confirm: Duration::from_millis(4000),
        rest: Duration::from_millis(200),
        settle: Duration::from_millis(2000),
        typing: Duration::from_millis(300),
        press_gap: Duration::from_millis(250),
        hold: Duration::from_millis(350),
        discard: Duration::from_millis(3000),
        quiet: Duration::from_millis(1000),
        frame: Duration::from_millis(33),
        echo: Duration::from_millis(100),
        same_press: Duration::from_millis(200),
        farewell: Duration::from_millis(1400),
        sink: Duration::from_millis(1200),
        encore: Duration::from_millis(1800),
        interlude: Duration::from_millis(400),
        openings: Openings::STANDARD,
    };

    pub fn enter(&self) -> Animation {
        Animation::new(self.base).with_easing(ease_out)
    }

    pub fn late(&self) -> Animation {
        Animation::new(self.base * 2).with_easing(|time| (time * 2.0 - 1.0).clamp(0.0, 1.0))
    }

    pub fn pulse(&self) -> Animation {
        Animation::new(self.blink).repeat_synced().with_max_fps(20.0).with_easing(|time| 0.5 + 0.5 * (time * std::f32::consts::TAU).cos())
    }

    pub fn sweep(&self) -> Animation {
        Animation::new(self.blink).repeat_synced().with_max_fps(30.0).with_easing(gpui::ease_in_out)
    }

    pub fn turn(&self) -> Animation {
        Animation::new(self.spin).repeat_synced().with_max_fps(30.0)
    }

    pub fn glide(&self) -> SpringConfig {
        SpringConfig::new(520.0, 42.0, 1.0)
    }
}

fn bezier(first: f32, second: f32, at: f32) -> f32 {
    let rest = 1.0 - at;
    3.0 * rest * rest * at * first + 3.0 * rest * at * at * second + at * at * at
}

pub fn curve([first_x, first_y, second_x, second_y]: [f32; 4], time: f32) -> f32 {
    if time <= 0.0 || time >= 1.0 {
        return time.clamp(0.0, 1.0);
    }
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..16 {
        let middle = f32::midpoint(low, high);
        if bezier(first_x, second_x, middle) < time { low = middle } else { high = middle }
    }
    bezier(first_y, second_y, f32::midpoint(low, high))
}

pub fn slide(time: f32) -> f32 {
    curve([0.3, 0.75, 0.0, 1.0], time)
}

pub fn travel(time: f32) -> f32 {
    curve(Motion::TRAVEL, time)
}

pub fn ease_out(time: f32) -> f32 {
    1.0 - (1.0 - time.clamp(0.0, 1.0)).powi(4)
}
