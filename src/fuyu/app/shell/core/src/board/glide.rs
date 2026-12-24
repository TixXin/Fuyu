use std::collections::BTreeMap;

use crate::motion::curve::EASE_OUT;

const NEAR: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Glide {
    x: f64,
    y: f64,
    since: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Glides {
    going: BTreeMap<String, Glide>,
}

impl Glides {
    pub fn start(&mut self, id: &str, x: f64, y: f64, now: f64) {
        if x.abs() <= NEAR && y.abs() <= NEAR {
            self.going.remove(id);
            return;
        }
        self.going.insert(id.to_owned(), Glide { x, y, since: now });
    }

    pub fn offset(&self, id: &str, length: f64, now: f64) -> (f64, f64) {
        let Some(glide) = self.going.get(id).filter(|_| length > 0.0) else {
            return (0.0, 0.0);
        };
        let left = 1.0 - EASE_OUT.at((now - glide.since) / length);
        (glide.x * left, glide.y * left)
    }

    pub fn settle(&mut self, length: f64, now: f64) -> bool {
        self.going.retain(|_, glide| now - glide.since < length);
        !self.going.is_empty()
    }

    pub fn stop(&mut self) {
        self.going.clear();
    }
}
