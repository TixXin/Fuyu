//! `pointer-monitor/v1`: screen hot regions and global pointer movement.
//!
//! The mouse is only read while a plugin watches [`PointerMonitorV1::moved`], or both holds
//! regions and watches [`PointerMonitorV1::region`]. While the session is locked, and on a screen
//! that another program covers full screen, the pointer counts as being in no region and no
//! movement is reported; `covered` of `windows/v1` tells which screens those are.

use std::{
    collections::{BTreeMap, HashSet},
    sync::{Mutex, MutexGuard, PoisonError},
};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "pointer-monitor/v1";

/// The most regions one plugin can watch at once.
pub const MAX_REGIONS: usize = 32;
/// The longest region id, in bytes.
pub const MAX_ID: usize = 128;
/// The longest enter or leave delay on a region, in milliseconds.
pub const MAX_DELAY_MS: u32 = 5_000;
/// The shortest interval between [`PointerMonitorV1::moved`] events, in milliseconds.
pub const MIN_THROTTLE_MS: u32 = 25;
/// The longest interval between [`PointerMonitorV1::moved`] events, in milliseconds.
pub const MAX_THROTTLE_MS: u32 = 2_000;

/// One screen rectangle to watch, in the units of `windows/v1` bounds: physical pixels on Windows,
/// points on macOS. The top-left corner of the primary display is `(0, 0)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Region {
    /// Chosen by the plugin, 1 to [`MAX_ID`] bytes.
    pub id: String,
    /// The left edge; negative left of the primary display.
    pub x: i32,
    /// The top edge.
    pub y: i32,
    /// The width, above zero.
    pub width: i32,
    /// The height, above zero.
    pub height: i32,
    /// How long the pointer must stay inside before entering is reported, in milliseconds, clamped
    /// to [`MAX_DELAY_MS`].
    #[serde(default)]
    pub enter_delay_ms: u32,
    /// How long the pointer must stay outside before leaving is reported, in milliseconds, clamped
    /// to [`MAX_DELAY_MS`].
    #[serde(default)]
    pub leave_delay_ms: u32,
}

impl Region {
    /// A region with zero enter and leave delays.
    pub const fn new(id: String, x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            id,
            x,
            y,
            width,
            height,
            enter_delay_ms: 0,
            leave_delay_ms: 0,
        }
    }

    /// Whether `(x, y)` lies inside this rectangle (left and top inclusive, right and bottom
    /// exclusive).
    pub fn contains(&self, x: i32, y: i32) -> bool {
        if self.width <= 0 || self.height <= 0 {
            return false;
        }
        let px = i64::from(x);
        let py = i64::from(y);
        let left = i64::from(self.x);
        let top = i64::from(self.y);
        px >= left && px < left + i64::from(self.width) && py >= top && py < top + i64::from(self.height)
    }
}

fuyu_api::setters!(Region {
    with_enter_delay_ms => enter_delay_ms: u32,
    with_leave_delay_ms => leave_delay_ms: u32,
});

/// Replace all watched regions of the calling plugin. An empty list clears them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct SetRegions {
    /// Up to [`MAX_REGIONS`] rectangles with distinct ids.
    pub regions: Vec<Region>,
}

impl SetRegions {
    /// Replace watched regions with `regions`.
    pub const fn new(regions: Vec<Region>) -> Self {
        Self { regions }
    }

    /// Validate region count, ids and dimensions.
    pub fn check(&self) -> Result<(), Failure> {
        if self.regions.len() > MAX_REGIONS {
            return Err(Failure::new(Failure::BAD_PARAMS, "too many regions"));
        }
        let mut ids = HashSet::with_capacity(self.regions.len());
        for region in &self.regions {
            if region.id.is_empty() || region.id.len() > MAX_ID {
                return Err(Failure::new(Failure::BAD_PARAMS, "region id is empty or too long"));
            }
            if !ids.insert(region.id.as_str()) {
                return Err(Failure::new(Failure::BAD_PARAMS, "duplicate region id"));
            }
            if region.width <= 0 || region.height <= 0 {
                return Err(Failure::new(Failure::BAD_PARAMS, "region size must be above zero"));
            }
        }
        Ok(())
    }
}

/// The pointer entered or left one of the plugin's watched regions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct RegionCrossed {
    /// [`Region::id`].
    pub id: String,
    /// True when entering the region, false when leaving it.
    pub entered: bool,
    /// Pointer x at the crossing, in physical pixels on Windows and points on macOS.
    pub x: i32,
    /// Pointer y at the crossing.
    pub y: i32,
    /// Whether the primary mouse button is held down.
    #[serde(default)]
    pub left_down: bool,
}

impl RegionCrossed {
    /// A crossing of region `id` at `(x, y)`.
    pub const fn new(id: String, entered: bool, x: i32, y: i32) -> Self {
        Self {
            id,
            entered,
            x,
            y,
            left_down: false,
        }
    }
}

fuyu_api::setters!(RegionCrossed { with_left_down => left_down: bool });

/// Parameters for watching global pointer movement.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct MoveWatch {
    /// Minimum interval between events in milliseconds. Zero uses [`MIN_THROTTLE_MS`]; clamped to
    /// [`MIN_THROTTLE_MS`]..=[`MAX_THROTTLE_MS`].
    pub throttle_ms: u32,
}

impl MoveWatch {
    /// Watch movement at the default throttle ([`MIN_THROTTLE_MS`]).
    pub const fn new() -> Self {
        Self { throttle_ms: 0 }
    }

    /// The throttle interval clamped to [`MIN_THROTTLE_MS`]..=[`MAX_THROTTLE_MS`].
    pub fn effective_throttle_ms(self) -> u32 {
        if self.throttle_ms == 0 {
            MIN_THROTTLE_MS
        } else {
            self.throttle_ms.clamp(MIN_THROTTLE_MS, MAX_THROTTLE_MS)
        }
    }
}

fuyu_api::setters!(MoveWatch { with_throttle_ms => throttle_ms: u32 });

/// Where the pointer is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct PointerAt {
    /// Horizontal position: physical pixels on Windows, points on macOS.
    pub x: i32,
    /// Vertical position.
    pub y: i32,
    /// Whether the primary mouse button is held down.
    #[serde(default)]
    pub left_down: bool,
}

impl PointerAt {
    /// Pointer coordinates with the primary button up.
    pub const fn new(x: i32, y: i32) -> Self {
        Self {
            x,
            y,
            left_down: false,
        }
    }
}

fuyu_api::setters!(PointerAt { with_left_down => left_down: bool });

service! {
    /// Screen hot regions and global pointer movement.
    pub trait PointerMonitor as PointerMonitorV1 = "pointer-monitor/v1" {
        /// Replace the screen regions watched for this plugin; an empty list clears them. Fails
        /// with `bad-params` when an id is empty, longer than [`MAX_ID`] or duplicated, when a
        /// size is not above zero, or when more than [`MAX_REGIONS`] regions are given.
        async fn set_regions(SetRegions) -> ();
        /// The pointer entered or left one of this plugin's regions.
        event region -> RegionCrossed;
        /// The pointer moved, throttled to [`MoveWatch::throttle_ms`].
        event moved(MoveWatch) -> PointerAt;
    }
}

/// A pointer monitor service for plugin tests: it validates and records regions set by plugins.
#[derive(Default)]
pub struct FakePointerMonitor {
    state: Mutex<FakeState>,
}

#[derive(Default)]
struct FakeState {
    by_plugin: BTreeMap<String, Vec<Region>>,
    refusal: Option<Failure>,
}

impl FakePointerMonitor {
    /// Every region currently held across callers, in plugin order.
    pub fn regions(&self) -> Vec<Region> {
        self.lock()
            .by_plugin
            .values()
            .flat_map(|list| list.iter().cloned())
            .collect()
    }

    /// Regions currently held by `plugin`.
    pub fn regions_of(&self, plugin: &str) -> Vec<Region> {
        self.lock()
            .by_plugin
            .get(plugin)
            .cloned()
            .unwrap_or_default()
    }

    /// What [`PointerMonitor::set_regions`] fails with from here on; none lets calls succeed again.
    pub fn refuse(&self, failure: Option<Failure>) {
        self.lock().refusal = failure;
    }

    fn lock(&self) -> MutexGuard<'_, FakeState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl PointerMonitor for FakePointerMonitor {
    fn set_regions(
        &self,
        caller: Caller,
        request: SetRegions,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        let mut state = self.lock();
        if let Some(failure) = state.refusal.clone() {
            return Box::pin(async move { Err(failure) });
        }
        if let Err(failure) = request.check() {
            return Box::pin(async move { Err(failure) });
        }
        let owner = caller.plugin().unwrap_or_default().to_owned();
        if request.regions.is_empty() {
            state.by_plugin.remove(&owner);
        } else {
            state.by_plugin.insert(owner, request.regions);
        }
        Box::pin(async { Ok(()) })
    }
}

#[cfg(test)]
mod tests {
    use std::task::{Context, Poll, Waker};

    use super::*;

    fn now<T>(mut answer: BoxFuture<'_, Result<T, Failure>>) -> Result<T, Failure> {
        let mut context = Context::from_waker(Waker::noop());
        let Poll::Ready(answered) = answer.as_mut().poll(&mut context) else {
            panic!("the fake answers at once");
        };
        answered
    }

    #[test]
    fn region_bounds_and_validation_catch_bad_inputs() {
        let edge = Region::new("top".into(), -100, 0, 200, 8).with_enter_delay_ms(150);
        assert!(edge.contains(-100, 0) && edge.contains(99, 7));
        assert!(!edge.contains(100, 0) && !edge.contains(0, 8) && !edge.contains(-101, 0));
        let huge = Region::new("far".into(), i32::MAX - 4, 0, 10, 5);
        assert!(huge.contains(i32::MAX, 2));

        let fake = FakePointerMonitor::default();
        assert!(now(fake.set_regions(Caller::default(), SetRegions::new(vec![edge.clone()]))).is_ok());
        assert_eq!(fake.regions(), vec![edge.clone()]);

        let dup = SetRegions::new(vec![edge.clone(), edge]);
        assert!(now(fake.set_regions(Caller::default(), dup)).unwrap_err().is(Failure::BAD_PARAMS));
        let zero = SetRegions::new(vec![Region::new("bad".into(), 0, 0, 0, 10)]);
        assert!(now(fake.set_regions(Caller::default(), zero)).unwrap_err().is(Failure::BAD_PARAMS));
        assert!(now(fake.set_regions(Caller::default(), SetRegions::default())).is_ok());
        assert!(fake.regions().is_empty());
    }

    #[test]
    fn throttle_and_wire_shapes_round_trip() {
        assert_eq!(MoveWatch::new().effective_throttle_ms(), MIN_THROTTLE_MS);
        assert_eq!(MoveWatch::new().with_throttle_ms(5).effective_throttle_ms(), MIN_THROTTLE_MS);
        assert_eq!(MoveWatch::new().with_throttle_ms(9_000).effective_throttle_ms(), MAX_THROTTLE_MS);

        let crossed = RegionCrossed::new("left".into(), true, 0, 320).with_left_down(true);
        let json = serde_json::to_value(&crossed).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"id": "left", "entered": true, "x": 0, "y": 320, "leftDown": true})
        );
        let back: RegionCrossed = serde_json::from_value(json).unwrap();
        assert_eq!(back, crossed);
    }
}
