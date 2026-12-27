use std::{cell::RefCell, collections::HashMap, hash::Hash, rc::Rc};

use gpui::{AnyElement, App, Bounds, Canvas, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels, Window, canvas, point, px, size};

use crate::tween::Tween;

const FINEST: f32 = 4.0;
const SETTLES: u8 = 2;

struct Place {
    to: Bounds<Pixels>,
    sides: [Tween; 4],
    is_seen: bool,
}

fn sides(bounds: Bounds<Pixels>) -> [f32; 4] {
    [bounds.origin.x, bounds.origin.y, bounds.size.width, bounds.size.height].map(|side| (f32::from(side) * FINEST).round() / FINEST)
}

impl Place {
    fn new(to: Bounds<Pixels>) -> Self {
        Self { to, sides: sides(to).map(Tween::new), is_seen: true }
    }

    fn go(&mut self, to: Bounds<Pixels>, cx: &App) {
        self.to = to;
        for (side, to) in self.sides.iter_mut().zip(sides(to)) {
            side.aim(to, cx);
        }
    }

    fn now(&self, window: &Window, cx: &App) -> Bounds<Pixels> {
        let scale = window.scale_factor();
        let [x, y, width, height] = self.sides.each_ref().map(|side| px((side.now(window, cx) * scale).round() / scale));
        Bounds::new(point(x, y), size(width, height))
    }
}

struct Kept<K> {
    ground: Bounds<Pixels>,
    is_still: bool,
    resting: u8,
    places: HashMap<K, Place>,
}

pub struct Places<K>(Rc<RefCell<Kept<K>>>);

impl<K> Clone for Places<K> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<K> Default for Places<K> {
    fn default() -> Self {
        Self(Rc::new(RefCell::new(Kept { ground: Bounds::default(), is_still: true, resting: 0, places: HashMap::new() })))
    }
}

impl<K: Clone + Eq + Hash + 'static> Places<K> {
    pub fn ground(&self) -> Canvas<()> {
        let kept = Rc::clone(&self.0);
        canvas(
            move |bounds, _, _| {
                let mut kept = kept.borrow_mut();
                kept.is_still = kept.resting > 0 || kept.ground.size.width != bounds.size.width;
                kept.resting = kept.resting.saturating_sub(1);
                kept.ground = bounds;
                kept.places.retain(|_, place| std::mem::take(&mut place.is_seen));
            },
            |_, (), _, _| {},
        )
    }

    pub fn rest(&self) {
        self.0.borrow_mut().resting = SETTLES;
    }

    pub fn moves(&self, key: K, child: impl IntoElement) -> Moves<K> {
        Moves { places: self.clone(), key, child: child.into_any_element() }
    }

    pub fn backs(&self, key: K, paint: impl FnOnce(Bounds<Pixels>, &mut Window) + 'static) -> Canvas<Bounds<Pixels>> {
        let places = self.clone();
        canvas(move |bounds, window, cx| places.reach(key, bounds, window, cx), move |_, bounds, window, _| paint(bounds, window))
    }

    pub fn at(&self, key: &K) -> Option<Bounds<Pixels>> {
        let kept = self.0.borrow();
        let to = kept.places.get(key)?.to;
        Some(Bounds::new(to.origin + kept.ground.origin, to.size))
    }

    pub fn starts(&self, key: K, from: Bounds<Pixels>) {
        let mut kept = self.0.borrow_mut();
        let from = Bounds::new(from.origin - kept.ground.origin, from.size);
        kept.places.insert(key, Place::new(from));
    }

    fn reach(&self, key: K, bounds: Bounds<Pixels>, window: &Window, cx: &App) -> Bounds<Pixels> {
        let mut kept = self.0.borrow_mut();
        let (ground, is_still) = (kept.ground.origin, kept.is_still);
        let to = Bounds::new(bounds.origin - ground, bounds.size);
        let place = kept.places.entry(key).or_insert_with(|| Place::new(to));
        if is_still {
            *place = Place::new(to);
        } else {
            place.go(to, cx);
        }
        place.is_seen = true;
        let now = place.now(window, cx);
        Bounds::new(now.origin + ground, now.size)
    }
}

pub struct Moves<K> {
    places: Places<K>,
    key: K,
    child: AnyElement,
}

impl<K: Clone + Eq + Hash + 'static> Element for Moves<K> {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, (): &mut (), window: &mut Window, cx: &mut App) {
        let now = self.places.reach(self.key.clone(), bounds, window, cx);
        window.with_element_offset(now.origin - bounds.origin, |window| {
            self.child.prepaint(window, cx);
        });
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, (): &mut (), (): &mut (), window: &mut Window, cx: &mut App) {
        self.child.paint(window, cx);
    }
}
