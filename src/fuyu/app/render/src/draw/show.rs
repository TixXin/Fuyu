use app_kit::{
    Amount, unit, badge::Badge, empty::{Empty, EmptyKind}, icon::Icon, image::{Image, Source}, input::number_text, metric::{Figure, Metric}, progress::{Progress, ProgressStyle},
    text::Text, time_text::TimeText,
};
use fuyu_view as view;
use gpui::{AnyElement, App, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, div};

use crate::{at::At, convert};

const VIEWER_HEIGHT: f32 = 240.0;

pub(super) fn text(made: &view::Text, id: SharedString, at: &At) -> AnyElement {
    let at = at.clone();
    let mut text = Text::new(id, made.spans.iter().map(convert::span))
        .lines(usize::from(made.lines))
        .bold(made.bold)
        .selectable(made.selectable)
        .grow(made.grow)
        .on_link(move |url, _, _| at.link(&url));
    if let Some(paint) = convert::ink(made.tone, made.color) {
        text = text.paint(paint);
    }
    if made.size != view::Size::M {
        text = text.size(convert::size(made.size));
    }
    text.into_any_element()
}

pub(super) fn time_text(made: &view::TimeText, id: SharedString) -> AnyElement {
    let mut time = TimeText::new(id, convert::clock(&made.clock));
    if let Some(paint) = convert::ink(made.tone, made.color) {
        time = time.paint(paint);
    }
    if made.size != view::Size::M {
        time = time.size(convert::size(made.size));
    }
    time.into_any_element()
}

pub(super) fn icon(made: &view::Icon, id: SharedString, at: &At) -> AnyElement {
    let mut icon = Icon::new(convert::icon(&made.source, at)).size(convert::size(made.size)).spin(made.spin).name(made.name.clone());
    if let Some(paint) = convert::ink(made.tone, made.color) {
        icon = icon.paint(paint);
    }
    if let Some(badge) = &made.badge {
        icon = icon.badge(convert::badge(badge));
    }
    div().id(id).flex_none().child(icon).into_any_element()
}

pub(super) fn image(made: &view::Image, id: SharedString, at: &At) -> AnyElement {
    let qr = made.asset.strip_prefix("qr:");
    let mut image = if let Some(text) = qr {
        Image::qr(id, text, made.name.clone())
    } else {
        let image = if made.asset.starts_with("https://") {
            Image::loaded(id, made.asset.clone(), made.name.clone(), at.shared.remote.clone())
        } else {
            let source = Source::Key(at.picture(&made.asset).unwrap_or_default());
            Image::new(id, source, made.name.clone())
        };
        image.fit(convert::fit(made.fit)).radius(convert::radius(made.radius))
    };
    if let Some(ratio) = made.ratio.filter(|_| qr.is_none()) {
        image = image.ratio(ratio);
    }
    if made.width > 0 {
        image = image.width(made.width as f32);
    }
    if made.tallest > 0 {
        image = image.tallest(made.tallest as f32);
    }
    if !made.on.is_empty() {
        let (at, on) = (at.clone(), made.on.clone());
        image = image.on_press(move |_, _| at.act(&on, None));
    }
    image.into_any_element()
}

pub(super) fn chat(made: &view::Chat, at: &At) -> AnyElement {
    let entity = at.shared.drawn.borrow().chats.get(&made.id).cloned();
    div().w_full().min_w_0().h(unit(320.0)).children(entity).into_any_element()
}

pub(super) fn viewer(made: &view::Viewer, at: &At) -> AnyElement {
    let entity = at.shared.drawn.borrow().viewers.get(&std::ptr::from_ref(made).addr()).cloned();
    let height = if made.height == 0 { VIEWER_HEIGHT } else { made.height as f32 };
    div().w_full().h(unit(height)).children(entity).into_any_element()
}

pub(super) fn badge(made: &view::Badge) -> AnyElement {
    Badge::new(convert::badge(&made.kind)).paint(made.color.map_or_else(|| convert::tone(made.tone).into(), convert::own)).blink(made.blink).into_any_element()
}

pub(super) fn empty(made: &view::Empty, id: SharedString, at: &At) -> AnyElement {
    let kind = match made.kind {
        view::EmptyKind::Nothing => EmptyKind::Nothing,
        view::EmptyKind::NoMatch => EmptyKind::NoMatch,
        view::EmptyKind::Loading => EmptyKind::Loading,
        view::EmptyKind::Failed => EmptyKind::Failed,
        view::EmptyKind::Denied => EmptyKind::Denied,
        _ => EmptyKind::Nothing,
    };
    let mut empty = Empty::new(id, kind, made.title.clone()).hint(made.hint.clone()).icon(made.icon.clone());
    if let Some(action) = &made.action {
        empty = empty.action(super::button(action, "action".into(), at));
    }
    empty.into_any_element()
}

fn figure(made: &view::Figure, at: &At) -> Figure {
    match made {
        view::Figure::Text(text) => Figure::Text(text.clone().into()),
        view::Figure::Time(clock) => Figure::Time(convert::clock(clock)),
        view::Figure::Live(channel) => at.live(channel).map_or_else(|| Figure::Text("—".into()), Figure::Live),
        _ => Figure::Text("—".into()),
    }
}

pub(super) fn metric(made: &view::Metric, id: SharedString, at: &At) -> AnyElement {
    let mut metric = Metric::new(id, figure(&made.value, at))
        .unit(made.unit.clone())
        .caption(made.caption.clone())
        .size(convert::size(made.size))
        .paint(made.color.map_or_else(|| convert::tone(made.tone).into(), convert::own));
    if let Some(delta) = &made.delta {
        metric = metric.delta(delta.text.clone(), convert::tone(delta.tone));
    }
    metric.into_any_element()
}

pub(super) fn progress(made: &view::Progress, id: SharedString, at: &At, cx: &App) -> AnyElement {
    let amount = match &made.amount {
        view::Amount::Value(value) => Amount::Value(*value),
        view::Amount::Span { from, until, .. } => Amount::Span { from: *from, until: *until },
        view::Amount::Live(channel) => at.live(channel).map_or(Amount::Unknown, Amount::Live),
        _ => Amount::Unknown,
    };
    let mut progress = Progress::new(id, made.name.clone(), amount)
        .style(match made.style {
            view::ProgressStyle::Bar => ProgressStyle::Bar,
            view::ProgressStyle::Ring => ProgressStyle::Ring,
            view::ProgressStyle::Cells(cells) => ProgressStyle::Cells(cells),
            _ => ProgressStyle::Bar,
        })
        .size(convert::size(made.size))
        .steps(made.steps.iter().map(|(from, tone)| (*from, convert::tone(*tone))));
    if let Some(paint) = convert::ink(made.tone, made.color) {
        progress = progress.paint(paint);
    }
    match &made.center {
        Some(view::Figure::Text(text)) => progress = progress.center(SharedString::from(text.clone())),
        Some(view::Figure::Time(clock)) => progress = progress.center(TimeText::new("center", convert::clock(clock))),
        Some(view::Figure::Live(channel)) => {
            let words: SharedString = at.live(channel).map_or_else(SharedString::default, |live| {
                let live = live.read(cx);
                if live.text.is_empty() { live.value.map_or_else(SharedString::default, |value| number_text(value).into()) } else { live.text.clone() }
            });
            progress = progress.center(words);
        }
        _ => {}
    }
    progress.into_any_element()
}
