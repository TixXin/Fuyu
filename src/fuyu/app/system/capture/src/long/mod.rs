use std::time::Duration;

use app_system_image::{Scroller, Step};

use crate::screen::Picture;

#[cfg(test)]
mod tests;

pub const TICK: Duration = Duration::from_millis(45);
pub const LEAD: Duration = Duration::from_millis(180);
const SCROLL_WAIT: Duration = Duration::from_millis(320);
const NOTCH: i32 = 120;
const START_NOTCHES: i32 = 3;
const MAX_NOTCHES: i32 = 8;
const STILL_LIMIT: u32 = 2;
pub const MAX_LENGTH: u32 = 20_000;
const PREVIEW: (u32, u32) = (120, 360);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Ready,
    Scrolling,
    Paused,
    End,
    Fast,
    Full,
    Barred,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Steer {
    Toggle,
    Turn,
    Copy,
    Save,
    Cancel,
}

pub trait Wheel: Send + Sync + 'static {
    fn scroll(&self, centre: (i32, i32), amount: i32, sideways: bool) -> bool;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Progress {
    pub phase: Phase,
    pub length: u32,
    pub frames: u32,
    pub sideways: bool,
    pub paused: bool,
    pub preview: Option<Picture>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Tick {
    pub wheel: Option<i32>,
    pub progress: Option<Progress>,
}

pub struct Roll {
    width: u32,
    height: u32,
    stitcher: Scroller,
    previous: Vec<u8>,
    tried: bool,
    notches: i32,
    wheeled: Option<Duration>,
    still: u32,
    frames: u32,
    phase: Phase,
    paused: bool,
    sideways: bool,
}

fn transposed(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let (width, height) = (width as usize, height as usize);
    if rgba.len() != width * height * 4 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(rgba.len());
    for x in 0..width {
        for y in 0..height {
            let at = (y * width + x) * 4;
            out.extend_from_slice(&rgba[at..at + 4]);
        }
    }
    out
}

fn fits(picture: &Picture) -> bool {
    let pixels = u64::from(picture.width) * u64::from(picture.height);
    pixels > 0 && pixels.checked_mul(4) == Some(picture.rgba.len() as u64)
}

fn limit(across: u32) -> u32 {
    MAX_LENGTH.min(Scroller::max_height(across))
}

impl Roll {
    pub fn new(first: Picture) -> Option<Self> {
        let length = limit(first.width);
        if !fits(&first) || first.height > length {
            return None;
        }
        let pixels = first.rgba.to_vec();
        Some(Self {
            width: first.width,
            height: first.height,
            stitcher: Scroller::new(first.width, first.height, pixels.clone()),
            previous: pixels,
            tried: true,
            notches: START_NOTCHES,
            wheeled: None,
            still: 0,
            frames: 1,
            phase: if first.height == length { Phase::Full } else { Phase::Ready },
            paused: true,
            sideways: false,
        })
    }

    pub fn progress(&self, preview: bool) -> Progress {
        let preview = preview.then(|| {
            let (width, height, rgba) = self.stitcher.tail(PREVIEW.0, PREVIEW.1);
            let (width, height, rgba) = if self.sideways { (height, width, transposed(width, height, &rgba)) } else { (width, height, rgba) };
            let mut picture = Picture::blank(width, height);
            if picture.rgba.len() == rgba.len() {
                picture.rgba.copy_from_slice(&rgba);
            }
            picture
        });
        Progress { phase: self.phase, length: self.stitcher.height(), frames: self.frames, sideways: self.sideways, paused: self.paused, preview }
    }

    pub fn toggle(&mut self) -> Progress {
        if self.full() {
            return self.progress(false);
        }
        self.paused = !self.paused;
        if self.paused {
            if self.phase != Phase::End {
                self.phase = Phase::Paused;
            }
        } else {
            self.still = 0;
            self.wheeled = None;
            self.phase = Phase::Scrolling;
        }
        self.progress(false)
    }

    pub fn barred(&mut self) -> Progress {
        if self.full() {
            return self.progress(false);
        }
        self.paused = true;
        self.wheeled = None;
        self.phase = Phase::Barred;
        self.progress(false)
    }

    pub fn turn(&mut self) -> Option<Progress> {
        let (across, length) = if self.sideways { (self.width, self.height) } else { (self.height, self.width) };
        if self.frames != 1 || length > limit(across) {
            return None;
        }
        self.sideways = !self.sideways;
        let (width, height) = (self.width, self.height);
        self.stitcher = if self.sideways {
            Scroller::new(height, width, transposed(width, height, &self.previous))
        } else {
            Scroller::new(width, height, self.previous.clone())
        };
        self.notches = START_NOTCHES;
        if length == limit(across) {
            self.stop_at_limit();
        } else if self.full() {
            self.phase = Phase::Ready;
        }
        Some(self.progress(true))
    }

    pub(crate) fn full(&self) -> bool {
        self.phase == Phase::Full
    }

    fn stop_at_limit(&mut self) {
        self.paused = true;
        self.wheeled = None;
        self.phase = Phase::Full;
    }

    pub fn frame(&mut self, now: Duration, frame: Picture) -> Tick {
        if self.full() || (frame.width, frame.height) != (self.width, self.height) || !fits(&frame) {
            return Tick::default();
        }
        if *frame.rgba != *self.previous.as_slice() {
            self.previous = frame.rgba.to_vec();
            self.tried = false;
            return Tick::default();
        }
        if !self.tried {
            self.tried = true;
            return self.take();
        }
        if self.paused {
            return Tick::default();
        }
        match self.wheeled {
            None => {
                self.wheeled = Some(now);
                Tick { wheel: Some(self.notches * NOTCH), progress: None }
            }
            Some(at) if now.saturating_sub(at) >= SCROLL_WAIT => {
                self.wheeled = None;
                self.still += 1;
                if self.still < STILL_LIMIT {
                    return Tick::default();
                }
                self.paused = true;
                self.phase = Phase::End;
                Tick { wheel: None, progress: Some(self.progress(false)) }
            }
            Some(_) => Tick::default(),
        }
    }

    fn take(&mut self) -> Tick {
        let length = limit(if self.sideways { self.height } else { self.width });
        let pixels = if self.sideways { transposed(self.width, self.height, &self.previous) } else { self.previous.clone() };
        let Ok(step) = self.stitcher.try_push(pixels, Some(length)) else {
            self.stop_at_limit();
            return Tick { wheel: None, progress: Some(self.progress(false)) };
        };
        match step {
            Step::Added(shift) => {
                self.frames += 1;
                self.still = 0;
                if self.wheeled.take().is_some() && shift.saturating_mul(3) < self.stitcher.band() {
                    self.notches = (self.notches + 1).min(MAX_NOTCHES);
                }
                if self.stitcher.height() >= length {
                    self.stop_at_limit();
                } else if !self.paused {
                    self.phase = Phase::Scrolling;
                } else if self.phase != Phase::Ready {
                    self.phase = Phase::Paused;
                }
                Tick { wheel: None, progress: Some(self.progress(true)) }
            }
            Step::Lost => {
                self.phase = Phase::Fast;
                let back = self.wheeled.take().map(|_| -(self.notches * NOTCH / 2));
                if back.is_some() {
                    self.notches = (self.notches / 2).max(1);
                }
                Tick { wheel: back, progress: Some(self.progress(false)) }
            }
            Step::Unchanged => Tick::default(),
        }
    }

    pub fn finish(self) -> Picture {
        let across = if self.sideways { self.height } else { self.width };
        let (length, rgba) = self.stitcher.finish();
        let (width, height, rgba) = if self.sideways { (length, across, transposed(across, length, &rgba)) } else { (across, length, rgba) };
        let mut picture = Picture::blank(width, height);
        if picture.rgba.len() == rgba.len() {
            picture.rgba.copy_from_slice(&rgba);
        }
        picture
    }
}
