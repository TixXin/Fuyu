use std::{sync::Arc, time::Duration};

use app_kit::image_annotate::Picture;
use gpui::{Context, ImageFrame, RenderImage, Window};

use super::{Pin, rules};

fn texture(picture: &Picture) -> Option<Arc<RenderImage>> {
    let mut pixels = picture.rgba();
    pixels
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .for_each(|pixel| pixel.swap(0, 2));
    let frame =
        ImageFrame::from_bgra(picture.width(), picture.height(), pixels, Duration::ZERO).ok()?;
    Some(Arc::new(RenderImage::from_frames([frame])))
}

impl Pin {
    fn needed(&self) -> (u32, u32) {
        let side = self.folded.then(|| self.size().0 as f32 * self.backing);
        rules::decoded(self.natural, self.scaled(), side)
    }

    pub(super) fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let needed = self.needed();
        if self.hidden || needed == self.wanted {
            return;
        }
        self.wanted = needed;
        let source = Arc::clone(&self.source);
        let decoding = cx.background_executor().spawn(async move {
            source
                .decode(needed.0, needed.1)
                .and_then(|picture| texture(&picture))
        });
        self.loading = Some(cx.spawn_in(window, async move |pin, cx| {
            let made = decoding.await;
            drop(pin.update_in(cx, |pin, window, cx| {
                if made.is_none() {
                    log::warn!("the picture of a pin could not be read");
                }
                if let Some(old) = std::mem::replace(&mut pin.texture, made) {
                    cx.drop_image(old, Some(window));
                }
                cx.notify();
            }));
        }));
    }

    pub fn drawn(&self) -> Option<(u32, u32)> {
        let size = self.texture.as_ref()?.size(0);
        Some((u32::from(size.width), u32::from(size.height)))
    }
}
