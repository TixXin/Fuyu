use app_kit::{Theme, input::editor_focus};
use app_shell_settings::FreshSettings;
use gpui::{
    AppContext, AsyncApp, InputEvent, KeyUpEvent, Keystroke, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, PlatformInput, point, px,
};
use image::codecs::png::{CompressionType, FilterType, PngEncoder};

use super::{Case, Done, Render, WindowHandle};

pub struct Walk<'a, T: Render> {
    pub view: WindowHandle<T>,
    pub case: &'a Case,
}

impl<T: Render + 'static> Walk<'_, T> {
    pub fn record(&self, step: &str, cx: &mut AsyncApp) -> Done<()> {
        cx.update(|cx| cx.update_window(self.view.into(), |_, window, cx| {
            println!("{step} · 焦点 {:?} {:?}", editor_focus(window, cx), window.focused(cx));
        }))?;
        self.case.source.record(step);
        Ok(())
    }

    pub async fn frames(&self, n: usize, cx: &mut AsyncApp) -> Done<()> {
        let frame = cx.update(|cx| Theme::of(cx).motion.frame);
        for _ in 0..n {
            cx.update(|cx| cx.update_window(self.view.into(), |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            }))?;
            cx.background_executor().timer(frame).await;
        }
        Ok(())
    }

    pub async fn keys(&self, keys: &[&'static str], cx: &mut AsyncApp) -> Done<()> {
        for key in keys {
            let keystroke = Keystroke::parse(key)?;
            cx.update(|cx| cx.update_window(self.view.into(), |_, window, cx| {
                window.dispatch_keystroke(keystroke.clone(), cx);
                window.dispatch_event(KeyUpEvent { keystroke }.to_platform_input(), cx);
            }))?;
            self.frames(2, cx).await?;
        }
        self.record(&keys.join(" → "), cx)?;
        Ok(())
    }

    pub async fn click(&self, x: f32, y: f32, n: usize, cx: &mut AsyncApp) -> Done<()> {
        let position = point(px(x), px(y));
        let button = MouseButton::Left;
        for click_count in 1..=n {
            for event in [
                PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }),
                PlatformInput::MouseDown(MouseDownEvent {
                    button, position, click_count, modifiers: Default::default(), first_mouse: false,
                }),
                PlatformInput::MouseUp(MouseUpEvent {
                    button, position, click_count, modifiers: Default::default(),
                }),
            ] {
                cx.update(|cx| cx.update_window(self.view.into(), |_, window, cx| {
                    window.dispatch_event(event, cx);
                }))?;
                self.frames(1, cx).await?;
            }
        }
        self.frames(4, cx).await?;
        self.record(&format!("点击 {x},{y} × {n}"), cx)?;
        Ok(())
    }

    pub async fn shot(&self, name: &str, cx: &mut AsyncApp) -> Done<()> {
        self.frames(4, cx).await?;
        let picture = cx.update(|cx| cx.update_window(self.view.into(), |_, window, cx| {
            println!("{name} · 缩放 {} · 焦点 {:?}", window.scale_factor(), editor_focus(window, cx));
            window.render_to_image()
        }))??;
        self.case.source.record(name);
        let path = self.case.folder.join(format!("{name}.png"));
        cx.background_spawn(async move {
            let size = picture.size();
            let mut bytes = picture.into_bytes();
            for pixel in bytes.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            let image = image::RgbaImage::from_raw(size.width.0 as u32, size.height.0 as u32, bytes).unwrap();
            let output = std::fs::File::create(path).map_err(|error| error.to_string())?;
            image.write_with_encoder(PngEncoder::new_with_quality(output, CompressionType::Best, FilterType::Adaptive))
                .map_err(|error| error.to_string())
        }).await?;
        Ok(())
    }

    pub async fn close(self, cx: &mut AsyncApp) -> Done<()> {
        let weak = cx.update(|cx| self.view.update(cx, |_, window, cx| {
            window.remove_window();
            cx.weak_entity()
        }))?;
        let frame = cx.update(|cx| Theme::of(cx).motion.frame);
        cx.background_executor().timer(frame).await;
        println!("窗口已释放 {}", weak.upgrade().is_none());
        Ok(())
    }
}

impl Walk<'_, FreshSettings> {
    pub async fn page(&self, page: &'static str, cx: &mut AsyncApp) -> Done<()> {
        cx.update(|cx| self.view.update(cx, |view, window, cx| view.go(page.into(), window, cx)))?;
        self.frames(5, cx).await?;
        self.case.source.record(page);
        Ok(())
    }
}
