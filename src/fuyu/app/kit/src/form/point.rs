use std::time::Duration;

use gpui::{Bounds, Context, Pixels, ScrollHandle, SharedString, Task, point, px};

use super::{Form, spec::found};
use crate::popup::notify_later;

const SHOWN: Duration = Duration::from_millis(1_800);
const HEAD: f32 = 0.25;
const MOST_TRIES: u8 = 6;

pub(super) struct Pointed {
    pub key: SharedString,
    scroll: Option<ScrollHandle>,
    tries: u8,
    _over: Task<()>,
}

impl Form {
    pub fn point(&mut self, key: impl Into<SharedString>, scroll: Option<ScrollHandle>, cx: &mut Context<Self>) {
        let over = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SHOWN).await;
            let _ = this.update(cx, |this, cx| {
                this.pointed = None;
                cx.notify();
            });
        });
        let key = key.into();
        let is_shown = found(&self.spec.sections, &self.query, self.sounds).iter()
            .any(|(at, fields)| fields.iter().any(|field| self.spec.sections[*at].fields[*field].key == key));
        self.is_stale |= !is_shown;
        self.pointed = Some(Pointed { key, scroll, tries: 0, _over: over });
        cx.notify();
    }

    pub(super) fn reach(&mut self, row: Bounds<Pixels>, cx: &mut Context<Self>) {
        let Some(pointed) = self.pointed.as_mut() else {
            return;
        };
        let Some(scroll) = pointed.scroll.as_ref().cloned() else {
            return;
        };
        let room = scroll.bounds();
        let max_y = scroll.max_offset().y.abs();
        let outside = row.top() < room.top() || row.bottom() > room.bottom();
        if room.size.height <= px(0.0) || row.size.height <= px(0.0) || (outside && max_y <= px(0.0)) {
            if pointed.tries < MOST_TRIES {
                pointed.tries += 1;
                notify_later(cx);
            } else {
                pointed.scroll = None;
            }
            return;
        }
        pointed.scroll = None;
        if !outside {
            return;
        }
        let now = scroll.offset();
        let wanted = now.y + room.top() + room.size.height * HEAD - row.top();
        scroll.set_offset(point(now.x, wanted.clamp(-max_y, px(0.0))));
        notify_later(cx);
    }
}
