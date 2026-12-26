use fuyu_view as view;
use fuyu_view::{Node, Size, column, row};

pub fn banner(banner: &view::Banner) -> Node {
    let mut words = column([Node::from(view::text(banner.title.clone()).bold().lines(2))]).gap(Size::Xs).grow();
    if !banner.body.is_empty() {
        words = words.push(view::text(banner.body.clone()).dim().size(Size::S).lines(3));
    }
    if let Some(content) = &banner.content {
        words = words.push(content.as_ref().clone());
    }
    if !banner.buttons.is_empty() {
        let mut buttons = row(banner.buttons.iter().cloned().map(Node::Button)).gap(Size::S).wrap();
        buttons.align = view::Align::End;
        words = words.push(buttons);
    }
    let mut made = row(Vec::<Node>::new()).padded();
    made.align = view::Align::Start;
    if let Some(source) = &banner.icon {
        made = made.push(view::Icon::of(source.clone()).size(Size::L).tone(banner.tone));
    }
    made = made.push(words);
    made.on = banner.on.clone();
    made.name = banner.title.clone();
    made.into()
}

pub fn trail(trail: &view::Trail) -> Node {
    let mut made = row(Vec::<Node>::new()).gap(Size::Xs);
    if let Some(source) = &trail.icon {
        made = made.push(view::Icon::of(source.clone()).size(Size::S).tone(trail.tone));
    }
    if !trail.text.is_empty() {
        made = made.push(view::text(trail.text.clone()).size(Size::S).tone(trail.tone).lines(1));
    }
    if let Some(clock) = &trail.time {
        made = made.push(view::time_text(clock.clone()).size(Size::S).tone(trail.tone));
    }
    if let Some(amount) = &trail.progress {
        made = made.push(view::progress(trail.name.clone(), amount.clone()).ring().size(Size::Xs).tone(trail.tone));
    }
    made.on = trail.on.clone();
    made.name = trail.name.clone();
    made.into()
}
