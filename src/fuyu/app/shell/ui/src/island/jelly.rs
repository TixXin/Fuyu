use app_kit::{
    Reached, Theme, Tone,
    icon::IconSource,
    jellyfish::{ARRIVES_MS, Jellyfish, LEAVES_MS, Pose, STILL_AFTER_MS, TALL, pose},
    lively,
};
use app_shell_core::arbiter::{banner::Banner, form::JELLY_SECONDS, notices::Mode};
use app_shell_native::Outline;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use super::{Island, now};
use crate::words::named;

const WIDE: f32 = 56.0;
const ROOM: f32 = 1.12;
const GAP: f32 = 2.0;

struct Visit {
    plugin: String,
    id: String,
    name: SharedString,
    icon: IconSource,
    tone: Tone,
    since: f64,
    back: Option<f64>,
}

#[derive(Default)]
pub(super) struct Jelly(Option<Visit>);

impl Jelly {
    pub(super) fn is_moving(&self, at: f64) -> bool {
        self.0.as_ref().is_some_and(|visit| match visit.back {
            Some(back) => at - back < LEAVES_MS,
            None => at - visit.since < STILL_AFTER_MS,
        })
    }

    pub(super) fn due_at(&self) -> Option<f64> {
        self.0.as_ref()?.back.map(|back| back + LEAVES_MS)
    }
}

impl Island {
    pub(super) fn sends_jelly(&self, banner: &Banner) -> bool {
        !self.is_open() && !self.is_tucked() && !self.flashing()
            && self.mode_of(banner) == Mode::Jelly && !self.reminders.is_revealed(banner)
    }

    pub(super) fn sync_jelly(&mut self, cx: &mut Context<Self>) {
        self.sync_drops(cx);
        self.sync_labels(cx);
        let at = now(cx);
        let still = self.stands_still(cx);
        self.jelly.0.take_if(|visit| visit.back.is_some_and(|back| still || at - back >= LEAVES_MS));
        let shown = self.desk.banners().shown().filter(|banner| self.sends_jelly(banner));
        if let (Some(banner), Some(visit)) = (shown, &self.jelly.0)
            && banner.is(&visit.plugin, &visit.id) && visit.back.is_none()
        {
            return;
        }
        let fresh = shown.and_then(|banner| {
            let notice = self.notices.iter().find(|one| one.banner.is(&banner.plugin, &banner.id))?;
            Some(Visit {
                plugin: banner.plugin.clone(),
                id: banner.id.clone(),
                name: named(&banner.title, &banner.body, Self::theme(cx).lang),
                icon: notice.icon.clone().unwrap_or_else(|| IconSource::Name("mail".into())),
                tone: notice.tone,
                since: if still { at - STILL_AFTER_MS } else { at },
                back: None,
            })
        });
        if fresh.is_some() {
            self.desk.panel_until(JELLY_SECONDS, at);
            self.jelly.0 = fresh;
        } else if self.is_open() || self.shows_card() {
            self.jelly.0 = None;
        } else if let Some(visit) = &mut self.jelly.0 {
            visit.back.get_or_insert(at.max(visit.since + ARRIVES_MS / 2.0));
        }
    }

    pub(super) fn jelly_area(&self, shape: Outline) -> Option<Outline> {
        self.jelly.0.as_ref()?;
        if self.picture.is_some() || self.is_hidden() || self.lets_through() || self.is_open() {
            return None;
        }
        let above = self.put.stage().is_anchored_below();
        let height = WIDE * TALL * ROOM;
        let tags = [self.tags_area(shape), self.drops_area(shape)].into_iter().flatten().map(|area| area.height + GAP).sum::<f32>();
        Some(Outline {
            left: shape.left + (shape.width - WIDE) / 2.0,
            top: if above { shape.top - tags - GAP - height } else { shape.top + shape.height + tags + GAP },
            width: WIDE,
            height,
            ..Outline::default()
        })
    }

    pub(super) fn draw_jelly(&self, theme: &Theme, shape: Outline, cx: &mut Context<Self>) -> Option<AnyElement> {
        let area = self.jelly_area(shape)?;
        let visit = self.jelly.0.as_ref()?;
        let at = now(cx);
        let still = self.stands_still(cx);
        let Pose { out, lift } = pose(at - visit.since, visit.back.filter(|_| !still).map(|back| at - back));
        let above = self.put.stage().is_anchored_below();
        let tall = WIDE * TALL;
        let top = if above { area.height - tall * out } else { tall * (out - 1.0) };
        let (plugin, id) = (visit.plugin.clone(), visit.id.clone());
        let focus = theme.colors.focus;
        let made = div()
            .id("jelly-post")
            .role(Role::Button)
            .aria_label(visit.name.clone())
            .absolute()
            .left(px(area.left)).top(px(area.top)).w(px(area.width)).h(px(area.height))
            .overflow_hidden()
            .rounded(theme.radius(app_kit::Radius::Medium))
            .tab_index(0).tab_stop(lively(cx)).cursor_pointer()
            .focus_visible(move |style| style.border_1().border_color(focus))
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_activate(cx.listener(move |island, _, window, cx| {
                cx.stop_propagation();
                island.press_jelly(&plugin, &id, window, cx);
            }))
            .child(div().absolute().left_0().top(px(top)).child(
                Jellyfish::new("jelly", visit.name.clone()).width(WIDE).tone(visit.tone).lift(lift).letter(visit.icon.clone()),
            ));
        Some(made.into_any_element())
    }

    fn press_jelly(&mut self, plugin: &str, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.desk.banners().shown().is_some_and(|banner| banner.is(plugin, id) && self.sends_jelly(banner)) {
            self.jelly.0 = None;
            self.reveal(plugin.to_owned(), id.to_owned(), window, cx);
        }
    }
}
