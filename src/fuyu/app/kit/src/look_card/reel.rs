use std::{rc::Rc, time::Duration};

use gpui::{App, Window};

use super::Scene;
use crate::{control::clock, theme::lively};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beat {
    pub scene: Scene,
    pub glint: Option<f32>,
    pub tag: f32,
}

impl From<Scene> for Beat {
    fn from(scene: Scene) -> Self {
        Self { scene, glint: None, tag: 0.0 }
    }
}

#[derive(Clone)]
pub struct Reel {
    pub lasts: Duration,
    pub since: Option<Duration>,
    pub frame: Rc<dyn Fn(Duration) -> Beat>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Playing {
    pub since: Duration,
    pub lasts: Duration,
}

pub(super) fn gone(playing: Option<Playing>, window: &Window, cx: &App) -> Option<f32> {
    let playing = playing.filter(|playing| !playing.lasts.is_zero() && lively(cx) && !cx.reduce_motion())?;
    window.request_animation_frame();
    let into = clock(cx).saturating_sub(playing.since).as_nanos() % playing.lasts.as_nanos();
    Some((into as f64 / playing.lasts.as_nanos() as f64) as f32)
}

pub(super) fn beat(reel: &Reel, window: &Window, cx: &App) -> Beat {
    let Some(since) = reel.since.filter(|_| lively(cx) && !cx.reduce_motion()) else { return (reel.frame)(reel.lasts) };
    window.request_animation_frame();
    let gone = clock(cx).saturating_sub(since).as_nanos() % reel.lasts.as_nanos().max(1);
    (reel.frame)(Duration::from_nanos(gone as u64))
}
