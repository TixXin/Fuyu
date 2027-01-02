use std::sync::Arc;

use app_kit::{form::{Form, FormSlide, Value}, slider::{SlideId, SlidePhase}};
use app_shell_core::settings::Side;
use gpui::{Context, Entity, EntityId, SharedString};

use super::{FreshSettings, LookSnapshot, TARGET, is_look};

pub(super) struct Movement {
    form: EntityId,
    id: Option<SlideId>,
    side: Side,
    original: Arc<LookSnapshot>,
    commit: Option<f64>,
}

impl Movement {
    pub(super) fn untagged(&self) -> bool {
        self.id.is_none()
    }

    pub(super) fn is_active(&self, form: EntityId, side: Side) -> bool {
        self.form == form && self.side == side && self.commit.is_none()
    }

    pub(super) fn original(&self, form: EntityId, side: Side, value: &Value) -> Option<&LookSnapshot> {
        if self.form != form || self.side != side {
            return None;
        }
        if self.id.is_some() && self.commit.map(Value::Number).as_ref() != Some(value) {
            return None;
        }
        Some(&self.original)
    }
}

pub(super) fn same_side(side: Side, key: &str, name: &str, before: &LookSnapshot, now: &LookSnapshot) -> bool {
    if before.same_raw(key, now) != Ok(true) {
        return false;
    }
    let (before, now) = (before.settings(), now.settings());
    match side {
        Side::Closed => before.when_closed.get(name) == now.when_closed.get(name),
        Side::Peek => before.when_peek.get(name) == now.when_peek.get(name),
        Side::Open => true,
    }
}

impl FreshSettings {
    pub(super) fn begin_look_slide(&mut self, key: &SharedString, id: Option<SlideId>) {
        let Some(original) = self.appearance.registered.get(key) else { return };
        let movement = Movement {
            form: self.form.entity_id(),
            id,
            side: self.side_shown(),
            original: Arc::clone(original),
            commit: None,
        };
        self.appearance.moving.insert(key.clone(), movement);
    }

    pub(in crate::fresh) fn look_slide(&mut self, form: Entity<Form>, slide: &FormSlide, cx: &mut Context<Self>) {
        if form != self.form || !is_look(&self.at) {
            return;
        }
        let key = &slide.key;
        let event = slide.event;
        match event.phase {
            SlidePhase::Start => {
                self.begin_look_slide(key, Some(event.id));
                return;
            }
            SlidePhase::Move => return,
            SlidePhase::Commit | SlidePhase::Cancel | SlidePhase::Unchanged => {}
        }
        let Some(moving) = self.appearance.moving.get_mut(key) else { return };
        if moving.form != form.entity_id() || moving.id != Some(event.id) {
            return;
        }
        if event.phase == SlidePhase::Commit {
            moving.commit = Some(event.value);
            let (this, key) = (cx.weak_entity(), key.clone());
            cx.defer(move |cx| {
                let _ = this.update(cx, |this, cx| {
                    if this.form == form && !form.read(cx).holding_slide(&key)
                        && this.appearance.moving.get(&key).is_some_and(|item| item.id == Some(event.id))
                    {
                        this.appearance.moving.remove(&key);
                        cx.notify();
                    }
                });
            });
        } else {
            self.appearance.moving.remove(key);
        }
        self.clear_slide_preview(key);
        cx.notify();
    }

    pub(super) fn clear_slide_preview(&mut self, key: &str) {
        if self.stage.opacity.is_some_and(|(shown, _)| shown == key) {
            self.stage.opacity = None;
            if key == TARGET {
                self.stage.dimmed = false;
            }
        }
    }

    pub(super) fn prune_look_slides(&mut self) {
        let form = self.form.entity_id();
        let page = &mut self.appearance;
        page.moving.retain(|key, item| item.form == form && item.commit.is_none() && page.registered.contains_key(key));
        if let Some((key, _)) = self.stage.opacity && !page.moving.contains_key(key) {
            self.clear_slide_preview(key);
        }
    }
}
