use app_kit::image_viewer::{ImageViewer, Laid, ViewerEvent, ViewerSpec};
use app_kit::image::Source;
use fuyu_view as view;
use gpui::{AppContext, Context, Entity, SharedString, Subscription};

use crate::{at::At, convert, page::Page};

#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct ViewerKey {
    pub row: Option<(SharedString, SharedString)>,
    pub name: String,
    pub ordinal: usize,
}

pub(crate) struct ViewerKept {
    entity: Entity<ImageViewer>,
    on_turn: view::Action,
    at: At,
    _heard: Subscription,
}

fn spec(made: &view::Viewer, at: &At) -> ViewerSpec {
    let source = Source::Key(at.picture(&made.asset).unwrap_or_default());
    let words = made.words.iter().map(|word| Laid {
        text: word.text.clone().into(),
        x: word.x,
        y: word.y,
        width: word.width,
        height: word.height,
        back: convert::swatch(&word.back),
        front: convert::swatch(&word.front),
    });
    ViewerSpec {
        words: words.collect(),
        words_opacity: made.words_opacity.unwrap_or(1.0),
        opacity: made.opacity.unwrap_or(1.0),
        tools: !made.bare,
        ..ViewerSpec::new(source, made.name.clone())
    }
}

impl Page {
    pub(super) fn keep_viewer(&mut self, key: ViewerKey, made: &view::Viewer, at: &At, new: bool, cx: &mut Context<Self>) -> Entity<ImageViewer> {
        if let Some(kept) = self.kept.viewers.get_mut(&key) {
            if new {
                let spec = spec(made, at);
                kept.entity.update(cx, |viewer, cx| viewer.respec(spec, cx));
                kept.on_turn = made.on_turn.clone();
            }
            return kept.entity.clone();
        }
        let given = spec(made, at);
        let entity = cx.new(|cx| ImageViewer::new(given, cx));
        let heard = {
            let key = key.clone();
            cx.subscribe(&entity, move |page, _, event: &ViewerEvent, _| page.hear_viewer(&key, *event))
        };
        let kept = ViewerKept { entity: entity.clone(), on_turn: made.on_turn.clone(), at: at.clone(), _heard: heard };
        self.kept.viewers.insert(key, kept);
        entity
    }

    fn hear_viewer(&mut self, key: &ViewerKey, event: ViewerEvent) {
        if let (Some(kept), ViewerEvent::Turned(quarter)) = (self.kept.viewers.get(key), event) {
            kept.at.act(&kept.on_turn, Some(quarter.into()));
        }
    }
}
