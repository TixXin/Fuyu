use std::rc::Rc;

use app_kit::{Draw, timeline::{Moment, Timeline, TimelineEvent, TimelineSpec}};
use fuyu_view as view;
use gpui::{AppContext, Context, Entity, IntoElement, SharedString, Subscription, div};

use super::list::{inside, part};
use crate::{at::At, convert, draw, page::Page};

pub(crate) struct TimelineKept {
    pub entity: Entity<Timeline>,
    pub empty: Option<Rc<view::Node>>,
    pub moments: Vec<Rc<view::Moment>>,
    made: view::Timeline,
    _heard: Subscription,
}

fn moment(timeline: &SharedString, made: &Rc<view::Moment>, top: &At) -> Moment {
    let at = At { row: Some((timeline.clone(), made.id.clone().into())), ..top.clone() };
    let meta = draw::names("meta:", &made.meta).into_iter().enumerate().map(|(place, id)| part(made, &at, id, move |moment: &view::Moment| moment.meta.get(place)));
    let buttons = draw::button_names("row:", &made.buttons).into_iter().enumerate().map(|(place, id)| {
        let (moment, at) = (Rc::clone(made), at.clone());
        let draw: Draw = Rc::new(move |_, _| {
            moment.buttons.get(place).map_or_else(|| div().into_any_element(), |button| draw::button(button, id.clone(), &at).into_any_element())
        });
        draw
    });
    Moment {
        id: made.id.clone().into(),
        at: made.at,
        until: made.until,
        all_day: made.all_day,
        tone: convert::tone(made.tone),
        title: made.title.iter().map(convert::span).collect(),
        meta: meta.collect(),
        buttons: buttons.collect(),
        inside: (!made.inside.is_empty()).then(|| {
            let (moment, at) = (Rc::clone(made), at.clone());
            let draw: Draw = Rc::new(move |window, cx| inside(&moment.inside, &at, window, cx));
            draw
        }),
        presses: !made.on.is_empty(),
    }
}

fn spec(made: &view::Timeline, moments: &[Rc<view::Moment>], empty: Option<&Rc<view::Node>>, top: &At, tallest: f32) -> TimelineSpec {
    let name = SharedString::from(made.id.clone());
    TimelineSpec {
        name: made.name.clone().into(),
        moments: moments.iter().map(|one| moment(&name, one, top)).collect(),
        days: !made.ungrouped,
        now: !made.hide_now,
        tallest: Some(tallest),
        empty: empty.map(|node| {
            let (node, at) = (Rc::clone(node), top.clone());
            let draw: Draw = Rc::new(move |window, cx| draw::node(&node, "empty".into(), &at, window, cx));
            draw
        }),
    }
}

impl Page {
    pub(super) fn keep_timeline(&mut self, made: &view::Timeline, cx: &mut Context<Self>) {
        if self.kept.timelines.get(&made.id).is_some_and(|kept| kept.made == *made) {
            return;
        }
        let top = At::top(&self.shared);
        let moments: Vec<_> = made.moments.iter().cloned().map(Rc::new).collect();
        let empty = made.empty.as_deref().map(|node| Rc::new(node.clone()));
        let given = spec(made, &moments, empty.as_ref(), &top, self.tallest);
        if let Some(kept) = self.kept.timelines.get_mut(&made.id) {
            kept.entity.update(cx, |timeline, cx| timeline.respec(given, cx));
            kept.made = made.clone();
            kept.moments = moments;
            kept.empty = empty;
            return;
        }
        let entity = cx.new(|cx| Timeline::new(given, cx));
        let name = made.id.clone();
        let heard = cx.subscribe(&entity, move |page, _, event: &TimelineEvent, _| page.hear_timeline(&name, event));
        let kept = TimelineKept { entity, empty, moments, made: made.clone(), _heard: heard };
        self.kept.timelines.insert(made.id.clone(), kept);
    }

    fn hear_timeline(&mut self, name: &str, event: &TimelineEvent) {
        let TimelineEvent::Press(id) = event else { return };
        let Some(moment) = self.kept.timelines.get(name).and_then(|kept| kept.moments.iter().find(|moment| moment.id == id.as_ref())) else { return };
        At::top(&self.shared).tell(&moment.on, Some(name.to_owned()), Some(moment.id.clone()), None);
    }
}
