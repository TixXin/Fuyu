use app_kit::canvas::{Canvas, Op, Part, Phase, Tint};
use fuyu_view::{self as view, CanvasOp, CanvasPhase, CanvasPoint};
use gpui::{AnyElement, IntoElement, SharedString};

use crate::{at::At, convert::{own, tone}};

pub(super) fn canvas(made: &view::Canvas, id: SharedString, at: &At) -> AnyElement {
    if made.check().is_err() {
        return super::blank();
    }
    let ops = made.ops.iter().map(|op| match op {
        CanvasOp::Line { from, to, width, tone: ink } => Op::Line(*from, *to, *width, tone(*ink)),
        CanvasOp::Rect { area, tone: ink } => Op::Rect(*area, tone(*ink)),
        CanvasOp::Circle { center, radius, tone: ink } => Op::Circle(*center, *radius, tone(*ink)),
        CanvasOp::Path { points, width, tone: ink } => Op::Path(points.clone(), *width, tone(*ink)),
        CanvasOp::Text { at, text, size, tone: ink } => Op::Text(*at, text.clone().into(), *size, tone(*ink)),
        CanvasOp::Image { area, asset } => Op::Image(*area, at.picture(asset).unwrap_or_default()),
        CanvasOp::Gradient { area, from, to, vertical } => Op::Gradient(*area, tone(*from), tone(*to), *vertical),
        CanvasOp::Clip { area } => Op::Clip(*area),
        CanvasOp::Restore => Op::Restore,
    }).collect();
    let mut board = Canvas::new(id, made.name.clone(), made.width, made.height, ops).tints(made.tints.iter().map(|tint| {
        let own = |color| own(color, fuyu_view::Tone::Plain);
        let from = own(tint.color);
        Tint { ops: tint.from as usize..tint.until as usize, from, to: tint.to.map_or(from, own) }
    }));
    board = board.parts(made.parts.iter().map(|part| Part {
        ops: part.from as usize..part.until as usize, key: part.motion.key.clone().into(),
        from: part.motion.from, to: part.motion.to, millis: part.motion.millis,
    }));
    if let Some(motion) = &made.motion {
        board = board.motion(motion.key.clone(), motion.from, motion.to, motion.millis);
    }
    if !at.still && !made.on.is_empty() {
        let (at, action) = (at.clone(), made.on.clone());
        board = board.on_point(move |(phase, (x, y)), _, _| {
            let phase = match phase {
                Phase::Click => CanvasPhase::Click,
                Phase::Start => CanvasPhase::Start,
                Phase::Drag => CanvasPhase::Drag,
                Phase::End => CanvasPhase::End,
                Phase::Cancel => CanvasPhase::Cancel,
            };
            let value = serde_json::to_value(CanvasPoint { phase, x, y }).ok();
            if phase == CanvasPhase::Drag {
                at.report(&action, value);
            } else {
                at.act(&action, value);
            }
        });
    }
    board.into_any_element()
}
