use app_kit::{Lang, Ring, Size, Theme, Tone, button::Button, text::Text, unit};
use app_shell_core::{
    open::collapse::{CollapseMode, Trigger},
    place::MonitorFollow,
    settings::IslandForm,
};
use gpui::{AnyElement, AppContext, Context, InteractiveElement, IntoElement, ParentElement, Render, StatefulInteractiveElement, Styled, Window, div, relative, prelude::FluentBuilder};

use super::{FreshSettings, pages};
use crate::row::say;

#[derive(Clone)]
struct Moving;

impl Render for Moving {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().w(unit(42.0)).h(unit(12.0)).rounded_full().bg(Theme::of(cx).colors.accent)
    }
}

impl FreshSettings {
    fn real(&self) -> Option<gpui::Entity<app_shell_ui::Island>> {
        self.stage.real.as_ref()?.upgrade()
    }

    fn move_island(&mut self, screen: &app_shell_native::Screen, cx: &mut Context<Self>) {
        let Some(real) = self.real() else { return };
        let lang = Theme::of(cx).lang;
        if let Err(error) = real.update(cx, |island, cx| island.try_place_on_display(screen, cx)) {
            let why = match error {
                app_shell_ui::DisplayMoveError::Dragging => ("正在拖动浮屿，松手后再试", "Finish dragging the island first"),
                app_shell_ui::DisplayMoveError::FollowMode => ("当前为自动跟随模式，请先切回手动位置", "Switch display follow mode to manual first"),
                app_shell_ui::DisplayMoveError::Disconnected => ("目标显示器已断开连接", "Target display is disconnected"),
                app_shell_ui::DisplayMoveError::Unplaceable => ("无法将浮屿移动到该显示器", "Could not place the island on this display"),
            };
            self.say_problem(crate::Word::NotDone, say(why, lang).as_ref(), cx);
        }
        cx.notify();
    }

    fn display_map(&self, theme: &Theme, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let real = self.real()?;
        let displays = real.read(cx).island_displays();
        let edge = real.read(cx).island_edge();
        let left = displays.iter().map(|(display, _)| display.area.left).min()?;
        let top = displays.iter().map(|(display, _)| display.area.top).min()?;
        let wide = (displays.iter().map(|(display, _)| display.area.right).max()? - left).max(1) as f32;
        let tall = (displays.iter().map(|(display, _)| display.area.bottom).max()? - top).max(1) as f32;
        let set = &self.known.island;
        let manual = set.screen == MonitorFollow::Primary;
        let handles: Vec<_> = (0..displays.len()).map(|index| {
            window.use_keyed_state(("display-focus", index), cx, |_, cx| cx.focus_handle()).read(cx).clone()
        }).collect();
        let map = div().relative().w_full().max_w(unit((136.0 * wide / tall).clamp(100.0, 620.0))).mx_auto().h(unit(136.0));
        let monitors = displays.iter().enumerate().map(|(index, (screen, here))| {
            let at = screen.area;
            let label = if screen.primary { say(("主屏", "Main"), theme.lang).to_string() } else { (index + 1).to_string() };
            let aria = match (*here, theme.lang) {
                (true, Lang::Zh) => format!("{label} · 当前显示"),
                (true, Lang::En) => format!("{label} · Current display"),
                (false, Lang::Zh) => format!("{label} · 点选移动"),
                (false, Lang::En) => format!("{label} · Select to move"),
            };
            let (click, drop_at, key_move) = (cx.weak_entity(), cx.weak_entity(), cx.weak_entity());
            let (target, landing, key_target) = (screen.clone(), screen.clone(), screen.clone());
            let handle = handles[index].clone();
            let accent = theme.colors.accent;
            let width = at.width().max(1) as f32;
            let height = at.height().max(1) as f32;
            let marker = (*here).then(|| {
                let base = div().id("island-marker").absolute().rounded_full().bg(accent)
                    .when(manual, |made| made.cursor_pointer().on_drag(Moving, |_, _, _, cx| cx.new(|_| Moving)));
                match edge {
                    Some(app_shell_core::place::Edge::Left) => base.left(unit(3.0)).top(relative(0.375)).w(unit(6.0)).h(relative(0.25)),
                    Some(app_shell_core::place::Edge::Right) => base.right(unit(3.0)).top(relative(0.375)).w(unit(6.0)).h(relative(0.25)),
                    _ => match screen.notch {
                        Some(cut) => base.top(relative(((cut.bottom - at.top) as f32 / height).clamp(0.0, 0.5) + 0.03)).w(relative(0.25)).h(unit(9.0)),
                        None => base.top(unit(3.0)).w(relative(0.25)).h(unit(9.0)),
                    },
                }
            });
            let work = div().absolute().left(relative((screen.work.left - at.left) as f32 / width))
                .top(relative((screen.work.top - at.top) as f32 / height))
                .w(relative(screen.work.width() as f32 / width))
                .h(relative(screen.work.height() as f32 / height)).bg(theme.colors.surface);
            let notch = screen.notch.map(|cut| div().absolute()
                .left(relative(((cut.left - at.left) as f32 / width).clamp(0.0, 1.0)))
                .top(relative(((cut.top - at.top) as f32 / height).clamp(0.0, 1.0)))
                .w(relative(cut.width() as f32 / width)).h(relative(cut.height() as f32 / height)).bg(theme.colors.text));
            div().absolute().left(relative((at.left - left) as f32 / wide)).top(relative((at.top - top) as f32 / tall))
                .w(relative(at.width() as f32 / wide)).h(relative(height / tall)).p(unit(2.0))
                .child(div().id(("display", index)).role(gpui::Role::Button).aria_label(aria).relative().size_full().rounded_md().overflow_hidden()
                    .bg(theme.colors.line_strong).ring(theme).border_color(if *here { accent } else { theme.colors.line })
                    .flex().items_center().justify_center().child(work).children(notch).children(marker)
                    .child(div().relative().child(label))
                    .when(!manual, |made| made.aria_disabled(true))
                    .when(manual, |made| made.track_focus(&handle.tab_stop(true))
                        .cursor_pointer().drag_over::<Moving>(move |style, _, _, _| style.border_color(accent))
                        .on_drop(move |_: &Moving, _, cx| {
                            let _ = drop_at.update(cx, |this, cx| this.move_island(&landing, cx));
                        })
                        .on_click(move |_, _, cx| {
                            let _ = click.update(cx, |this, cx| this.move_island(&target, cx));
                        })
                        .on_key_down(move |event: &gpui::KeyDownEvent, _, cx| {
                            let held = event.keystroke.modifiers;
                            if matches!(event.keystroke.key.as_str(), "enter" | "space") && !held.modified() && !event.is_held {
                                cx.stop_propagation();
                                let _ = key_move.update(cx, |this, cx| this.move_island(&key_target, cx));
                            }
                        })))
        });
        let follow = match set.screen {
            MonitorFollow::Primary => ("拖动岛或点选屏幕", "Drag the island or pick a display"),
            MonitorFollow::Cursor => ("跟随鼠标", "Follows pointer"),
            MonitorFollow::Foreground => ("跟随前台窗口", "Follows front window"),
        };
        let mut label = say(follow, theme.lang).to_string();
        if set.form != IslandForm::Notch {
            label.push_str(&format!("  ·  {} {} px", say(("距顶边", "Top gap"), theme.lang), set.margin_y));
        }
        let show_back = displays.len() > 1 || set.screen != MonitorFollow::Primary;
        let reset = cx.weak_entity();
        let back = Button::new("primary-display", say(("切回主屏", "Use main display"), theme.lang)).size(Size::S)
            .on_press(move |window, cx| {
                let _ = reset.update(cx, |this, cx| {
                    if this.known.island.screen != MonitorFollow::Primary {
                        this.topic_event(&app_kit::form::FormEvent::Change {
                            key: "island/screen".into(), value: app_kit::form::Value::Text("primary".into()),
                        }, window, cx);
                    }
                    if let Some(island) = this.real() {
                        island.update(cx, |island, cx| island.send_home(cx));
                    }
                    cx.notify();
                });
            });
        Some(div().w_full().flex().flex_col().gap(theme.space(Size::S))
            .child(map.children(monitors))
            .child(div().w_full().flex().items_center().gap(theme.space(Size::S))
                .child(div().min_w_0().flex_1().child(Text::plain("display-policy", label))).children(show_back.then_some(back))).into_any_element())
    }

    pub(super) fn exact_toggle(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let exact = self.stage.exact;
        let edit = cx.weak_entity();
        let mode = Button::new("size-entry", say(if exact { ("改用滑块", "Use sliders") } else { ("精确输入", "Enter values") }, lang))
            .size(Size::S).on_press(move |window, cx| {
                let _ = edit.update(cx, |this, cx| {
                    this.send_typed(window, cx);
                    this.stage.exact = !exact;
                    this.fill(window, cx);
                    cx.notify();
                });
            });
        div().w_full().flex().child(mode).into_any_element()
    }

    fn size_warning(&self, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        if self.at != pages::OPEN_PANEL {
            return None;
        }
        let real = self.real()?;
        let (screen, _) = real.read(cx).island_displays().into_iter().find(|(_, here)| *here)?;
        let set = &self.known.island;
        let scale = f64::from(screen.scale) * set.expanded_scale;
        let over = set.panel.width * scale > f64::from(screen.work.width()) || set.panel.height * scale > f64::from(screen.work.height());
        over.then(|| Text::plain("size-fit", say(("缩放后超出当前屏幕工作区，实际显示会受限", "Scaled size exceeds the current display workspace."), theme.lang)).lines(2).paint(Tone::Warn).into_any_element())
    }

    pub(super) fn sample(&self, theme: &Theme, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let lang = theme.lang;
        if pages::is_size(&self.at) {
            return self.size_warning(theme, cx);
        }
        if self.at == pages::BEHAVIOR {
            let set = &self.known.island;
            return (set.trigger == Trigger::Click && set.collapse == CollapseMode::Leave).then(||
                Text::plain("click-leave", say(("点击展开后，鼠标一移开仍会收起。需要保持展开时可选手动收起。", "Moving away still closes the panel after a click. Choose manual closing to keep it open."), lang)).size(Size::S).lines(3).paint(Tone::Dim).into_any_element());
        }
        if self.at == pages::PLACE {
            return self.display_map(theme, window, cx);
        }
        if !pages::is_look(&self.at) {
            return None;
        }
        let look = self.picture_look();
        let shown = self.themed(look.on(self.side_shown()), cx);
        if self.at == pages::TEXT {
            let missing = self.appearance.fonts().is_some_and(|fonts| look.font.as_ref().is_some_and(|font| !fonts.contains(font)));
            return missing.then(|| Text::plain("font-missing", say(("未找到所选字体，系统将使用替代字体", "Selected font unavailable. A fallback will be used."), lang)).paint(Tone::Warn).into_any_element());
        }
        let mut notes = Vec::new();
        if look.idle_dim && self.at == pages::MATERIAL {
            let idle = cx.weak_entity();
            let dim = self.stage.dimmed;
            notes.push(div().flex().child(Button::new("sample-idle", say(if dim { ("结束闲置", "End idle") } else { ("模拟闲置", "Simulate idle") }, lang))
                .size(Size::S).on_press(move |window, cx| {
                    let _ = idle.update(cx, |this, cx| {
                        if !dim {
                            this.show_stage(false, window, cx);
                            this.fill(window, cx);
                        }
                        this.stage.dimmed = !dim;
                        cx.notify();
                    });
                })).into_any_element());
        }
        if look.island_opacity < 0.4 || app_kit::contrast(shown.colors.text, shown.colors.base) < 4.5 {
            notes.push(Text::plain("contrast-warning", say(("当前文字可能难以辨认，请检查实际壁纸上的效果", "Text may be hard to read. Check it against your wallpaper."), lang)).paint(Tone::Warn).lines(2).into_any_element());
        }
        (!notes.is_empty()).then(|| div().w_full().flex().flex_col().gap(theme.space(Size::S)).children(notes).into_any_element())
    }
}
