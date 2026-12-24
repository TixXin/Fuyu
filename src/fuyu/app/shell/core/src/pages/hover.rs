use std::collections::BTreeMap;

pub const SETTLE_MS: f64 = 600.0;
pub const INTENT_MS: f64 = 120.0;
const REST_PX: f64 = 4.0;
const SLID_PX: f64 = 1.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HoverGate {
    last: Option<(f64, f64)>,
    anchor: Option<(f64, f64)>,
    settle_until: f64,
    spots: BTreeMap<String, f64>,
    blocked: Option<String>,
}

impl HoverGate {
    pub fn page_changed(&mut self, now: f64, spots: BTreeMap<String, f64>) {
        self.settle_until = now + SETTLE_MS;
        self.spots = spots;
        self.blocked = None;
        self.anchor = None;
    }

    pub fn moved(&mut self, x: f64, y: f64) -> bool {
        let moved = self.last != Some((x, y));
        self.last = Some((x, y));
        moved
    }

    pub fn restarts(&mut self, x: f64, y: f64) -> bool {
        let rests = self
            .anchor
            .is_some_and(|(from_x, from_y)| (x - from_x).hypot(y - from_y) <= REST_PX);
        if !rests {
            self.anchor = Some((x, y));
        }
        !rests
    }

    pub fn wait_ms(&self, delay_ms: f64, now: f64) -> f64 {
        (self.settle_until - now).max(0.0) + delay_ms.max(INTENT_MS)
    }

    pub fn tabs_moved(&mut self, hovered: Option<(&str, f64)>, current: &str) {
        let Some((page, left)) = hovered.filter(|(page, _)| *page != current) else {
            return;
        };
        if self
            .spots
            .get(page)
            .is_some_and(|before| (before - left).abs() > SLID_PX)
        {
            self.blocked = Some(page.to_owned());
        }
    }

    pub fn is_blocked(&self, page: &str) -> bool {
        self.blocked.as_deref() == Some(page)
    }

    pub fn left(&mut self, page: &str) {
        if self.is_blocked(page) {
            self.blocked = None;
        }
        self.anchor = None;
    }
}
