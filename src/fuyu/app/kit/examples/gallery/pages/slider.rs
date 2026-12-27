use app_kit::{Live, Size, Theme, Tone, input::number_text, slider::Slider, stack::Stack, text::Text};
use gpui::{App, AppContext, Context, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render, Styled, Window};

use super::{State, say, state};

struct Saved {
    saved: f64,
    preview: f64,
    commits: usize,
    escapes: usize,
}

impl Render for Saved {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = Theme::of(cx).lang;
        let moved = cx.weak_entity();
        let changed = cx.weak_entity();
        let slider = Slider::new("saved-slider", say(cx, "通知音量", "Alert level"), 0.0, 100.0, self.saved)
            .step(5.0)
            .unit("%")
            .reading(true)
            .on_move(move |value, _, cx| {
                let _ = moved.update(cx, |this, cx| {
                    this.preview = value;
                    cx.notify();
                });
            })
            .on_change(move |value, _, cx| {
                let _ = changed.update(cx, |this, cx| {
                    this.saved = value;
                    this.preview = value;
                    this.commits += 1;
                    cx.notify();
                });
            });
        let summary = match lang {
            app_kit::Lang::Zh => format!("已存 {}% · 预览 {}% · 提交 {} · 外层 Esc {}", number_text(self.saved), number_text(self.preview), self.commits, self.escapes),
            app_kit::Lang::En => format!("Saved {}% · Preview {}% · Commits {} · Outer Esc {}", number_text(self.saved), number_text(self.preview), self.commits, self.escapes),
        };
        gpui::div()
            .w_full()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" && !event.keystroke.modifiers.modified() && !event.is_held {
                    this.escapes += 1;
                    cx.notify();
                }
            }))
            .child(Stack::new("saved-demo").gap(Size::Xs).child(slider).child(Text::plain("summary", summary).size(Size::Xs).paint(Tone::Dim)))
    }
}

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    let volume = cx.new(|_| Live::number(40.0));
    let saved = cx.new(|_| Saved { saved: 50.0, preview: 50.0, commits: 0, escapes: 0 });
    vec![
        state("bound to a number", move |_, cx| {
            let bound = volume.clone();
            Slider::new("s", say(cx, "音量", "Volume"), 0.0, 100.0, 0.0).bound(volume.clone()).unit("%").reading(true).on_move(move |value, _, cx| {
                bound.update(cx, |live, cx| {
                    live.value = Some(value);
                    cx.notify();
                });
            })
        }),
        state("ends", |_, cx| {
            Stack::new("s").child(Slider::new("a", say(cx, "最小", "Least"), 0.0, 10.0, 0.0)).child(Slider::new("b", say(cx, "最大", "Most"), 0.0, 10.0, 10.0))
        }),
        state("small steps", |_, cx| Slider::new("s", say(cx, "透明度", "Opacity"), 0.0, 1.0, 0.65).step(0.05).reading(true)),
        state("off", |_, cx| Slider::new("s", say(cx, "亮度", "Brightness"), 0.0, 100.0, 70.0).reading(true).disabled(true)),
        state("commits on release · Esc cancels drag", move |_, _| saved.clone()),
    ]
}
