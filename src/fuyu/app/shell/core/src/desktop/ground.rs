use serde::{Deserialize, Serialize};

use super::frame::{Canvas, Frame};
use crate::place::Rect;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Home {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub key: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ground {
    pub id: String,
    pub area: Rect,
    pub work: Rect,
    pub unit: f64,
    pub primary: bool,
}

fn whole(value: f64) -> i32 {
    value.round() as i32
}

impl Ground {
    pub fn key(&self) -> String {
        let Rect {
            left,
            top,
            width,
            height,
        } = self.area;
        format!("{left},{top}:{width}x{height}")
    }

    pub fn home(&self) -> Home {
        Home {
            id: self.id.clone(),
            key: self.key(),
        }
    }

    pub fn canvas(&self) -> Canvas {
        Canvas {
            width: f64::from(self.work.width) / self.unit,
            height: f64::from(self.work.height) / self.unit,
        }
    }

    fn is_usable(&self) -> bool {
        self.work.is_usable() && self.canvas().is_good()
    }

    pub fn pixels(&self, frame: &Frame) -> Rect {
        let across = |value: f64| self.work.left + whole(value * self.unit);
        let down = |value: f64| self.work.top + whole(value * self.unit);
        let (left, top) = (across(frame.left), down(frame.top));
        let width = whole(frame.width * self.unit).max(1);
        let height = whole(frame.height * self.unit).max(1);
        Rect::new(left, top, width, height)
    }

    pub fn point(&self, x: i32, y: i32) -> (f64, f64) {
        (
            f64::from(x - self.work.left) / self.unit,
            f64::from(y - self.work.top) / self.unit,
        )
    }

    fn away(&self, x: i32, y: i32) -> i64 {
        let area = self.area;
        let gap = |at: i32, start: i32, length: i32| {
            i64::from((start - at).max(at - (start + length) + 1).max(0))
        };
        let across = gap(x, area.left, area.width);
        let down = gap(y, area.top, area.height);
        across * across + down * down
    }
}

pub fn under(grounds: &[Ground], x: i32, y: i32) -> Option<usize> {
    (0..grounds.len())
        .filter(|&at| grounds[at].is_usable())
        .min_by_key(|at| grounds[*at].away(x, y))
}

fn only(grounds: &[Ground], is_it: impl Fn(&Ground) -> bool) -> Option<usize> {
    let mut found = (0..grounds.len()).filter(|at| grounds[*at].is_usable() && is_it(&grounds[*at]));
    found.next().filter(|_| found.next().is_none())
}

pub fn own(home: &Home, grounds: &[Ground]) -> Option<usize> {
    let origin = home.key.split_once(':').map(|(origin, _)| origin);
    let by_id = || {
        (!home.id.is_empty())
            .then(|| only(grounds, |ground| ground.id == home.id))
            .flatten()
    };
    let by_key = || {
        (!home.key.is_empty())
            .then(|| only(grounds, |ground| ground.key() == home.key))
            .flatten()
    };
    let by_origin = || {
        let origin = origin.filter(|origin| !origin.is_empty())?;
        only(grounds, |ground| {
            ground.key().split_once(':').map(|(start, _)| start) == Some(origin)
        })
    };
    by_id().or_else(by_key).or_else(by_origin)
}

pub fn first(grounds: &[Ground]) -> Option<usize> {
    grounds
        .iter()
        .position(|ground| ground.primary && ground.is_usable())
        .or_else(|| grounds.iter().position(Ground::is_usable))
}
