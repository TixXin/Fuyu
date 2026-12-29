use app_kit::{Lang, Size, Theme, Tone, button::Button, text::Text, unit};
use app_shell_core::{
    open::{collapse::{CollapseMode, Trigger}, scenes::When},
    place::MonitorFollow,
    settings::{IslandForm, Side},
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

    fn behavior_summary(&self, lang: Lang) -> String {
        let set = &self.known.island;
        let zh = lang == Lang::Zh;
        let (open, close, wait) = (set.open_delay_ms, set.close_delay_ms, set.peek_auto_expand_ms);
        let first = match (set.trigger, zh) {
            (Trigger::Click, true) => "点击打开".to_owned(),
            (Trigger::Click, false) => "Click to open".to_owned(),
            (Trigger::Hover, true) => format!("悬停 {open:.0} ms 后展开"),
            (Trigger::Hover, false) => format!("Hover for {open:.0} ms to open"),
            (Trigger::Preview, true) if wait > 0.0 => format!("悬停 {open:.0} ms 后显示浮笺，再停留 {wait:.0} ms 展开"),
            (Trigger::Preview, false) if wait > 0.0 => format!("Hover for {open:.0} ms for a glance, then stay for {wait:.0} ms to open"),
            (Trigger::Preview, true) => format!("悬停 {open:.0} ms 后显示浮笺，点击展开"),
            (Trigger::Preview, false) => format!("Hover for {open:.0} ms for a glance, then click to open"),
        };
        let close = match (set.collapse, zh) {
            (CollapseMode::Leave, true) => format!("移开 {close:.0} ms 后收起"),
            (CollapseMode::Leave, false) => format!("Closes {close:.0} ms after leaving"),
            (CollapseMode::Outside, true) => "点击外部收起".to_owned(),
            (CollapseMode::Outside, false) => "Click outside to close".to_owned(),
            (CollapseMode::Manual, true) => "手动收起".to_owned(),
            (CollapseMode::Manual, false) => "Close manually".to_owned(),
        };
        let mut parts = vec![first, close];
        let count = set.collapse_by_page.len();
        if count > 0 {
            parts.push(if zh { format!("{count} 个页面单独设置了收起方式") } else { format!("Page overrides: {count}") });
        }
        match set.scenes.when() {
            When::Idle => {
                let seconds = set.tuck.idle_seconds;
                parts.push(if zh { format!("闲置 {seconds} 秒后贴边隐藏") } else { format!("Tucks after {seconds} s idle") });
            }
            When::Scenes => parts.push(say(("按场景隐藏", "Tucks in selected situations"), lang).to_string()),
            When::Never => {}
        }
        parts.join("  ·  ")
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
        let focus_color = theme.colors.focus;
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
                    .bg(theme.colors.line_strong).border_1().border_color(if *here { accent } else { theme.colors.line })
                    .flex().items_center().justify_center().child(work).children(notch).children(marker)
                    .child(div().relative().child(label))
                    .when(!manual, |made| made.aria_disabled(true))
                    .when(manual, |made| made.track_focus(&handle.tab_stop(true)).focus_visible(move |style| style.border_color(focus_color))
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

    fn size_options(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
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
        let mut row = div().w_full().flex().flex_wrap().items_center().gap(theme.space(Size::S)).child(mode);
        let mut sheet = div().w_full().flex().flex_col().gap(theme.space(Size::S));
        if self.at == pages::OPEN_PANEL {
            let set = &self.known.island;
            let size = set.panel;
            for (w, h) in [(480, 320), (640, 400), (800, 480)] {
                let this = cx.weak_entity();
                row = row.child(Button::new(("panel-preset", w as usize), format!("{w} × {h}")).size(Size::S)
                    .on_press(move |window, cx| {
                        let _ = this.update(cx, |this, cx| {
                            let from = this.known.island.clone();
                            let mut to = from.clone();
                            to.panel.width = f64::from(w);
                            to.panel.height = f64::from(h);
                            this.commit_size(from, to, window, cx);
                        });
                    }));
            }
            let own = self.stage.island.as_ref().and_then(|picture| picture.read(cx).picture_size().own);
            let message = if let Some(id) = own && let Some(own) = set.page_sizes.get(&id) {
                let name = self.known.facts.pages.iter().find(|page| page.key == id)
                    .map(|page| self.known.facts.page_name(page, lang)).unwrap_or_else(|| id.into());
                format!("{} · {} × {} px · {}", name, own.width, own.height,
                    say(("拖动修改该页，下面设置基础尺寸", "Drag to resize this page. Controls below set the base size."), lang))
            } else {
                format!("{} · {} × {} px", say(("基础尺寸", "Base size"), lang), size.width, size.height)
            };
            sheet = sheet.child(Text::plain("size-source", message).size(Size::S).lines(3));
            if let Some(real) = self.real() && let Some((screen, _)) = real.read(cx).island_displays().into_iter().find(|(_, here)| *here) {
                let scale = f64::from(screen.scale) * set.expanded_scale;
                if (size.width * scale > f64::from(screen.work.width())) || (size.height * scale > f64::from(screen.work.height())) {
                    sheet = sheet.child(Text::plain("size-fit", say(("缩放后超出当前屏幕工作区，实际显示会受限", "Scaled size exceeds the current display workspace."), lang)).lines(2).paint(Tone::Warn));
                }
            }
        }
        sheet.child(row).into_any_element()
    }

    pub(super) fn sample(&self, theme: &Theme, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let lang = theme.lang;
        if pages::is_size(&self.at) {
            return Some(self.size_options(theme, cx));
        }
        if self.at == pages::BEHAVIOR {
            let choices = [
                ("hover-leave", ("悬停开，移开收", "Hover and leave"), Trigger::Hover, CollapseMode::Leave),
                ("peek-outside", ("先预览，点外收", "Preview and click outside"), Trigger::Preview, CollapseMode::Outside),
                ("click-manual", ("点击开，手动收", "Click and close manually"), Trigger::Click, CollapseMode::Manual),
            ];
            let set = &self.known.island;
            let buttons = choices.map(|(id, label, trigger, collapse)| {
                let this = cx.weak_entity();
                Button::new(id, say(label, lang)).size(Size::S)
                    .disabled(set.trigger == trigger && set.collapse == collapse)
                    .on_press(move |window, cx| {
                        let _ = this.update(cx, |this, cx| {
                            this.end_act(window, cx);
                            let from = this.known.island.clone();
                            let mut to = from.clone();
                            to.trigger = trigger;
                            to.collapse = collapse;
                            this.commit_preview(from, to, crate::Word::TabBehavior, window, cx);
                        });
                    })
            });
            let warning = (set.trigger == Trigger::Click && set.collapse == CollapseMode::Leave).then(||
                Text::plain("click-leave", say(("点击展开后，鼠标一移开仍会收起。需要保持展开时可选手动收起。", "Moving away still closes the panel after a click. Choose manual closing to keep it open."), lang)).size(Size::S).lines(3).paint(Tone::Dim));
            return Some(div().w_full().flex().flex_col().gap(theme.space(Size::S))
                .child(Text::plain("behavior-summary", self.behavior_summary(lang)).lines(5).selectable(true))
                .children(warning).child(div().w_full().flex().flex_wrap().gap(theme.space(Size::S)).children(buttons)).into_any_element());
        }
        if self.at == pages::PLACE {
            return self.display_map(theme, window, cx);
        }
        if !pages::is_look(&self.at) {
            return None;
        }
        let baseline = self.stage.compare;
        let before = cx.weak_entity();
        let compare = Button::new("compare-look", say(if baseline { ("返回当前效果", "Show current") } else { ("对比打开时", "Show original") }, lang))
            .size(Size::S).on_press(move |_, cx| {
                let _ = before.update(cx, |this, cx| {
                    this.stage.compare = !this.stage.compare;
                    cx.notify();
                });
            });
        let mut row = div().w_full().flex().flex_wrap().items_center().gap(theme.space(Size::S)).child(compare);
        let mut sheet = div().w_full().flex().flex_col().gap(theme.space(Size::S));
        let look = self.picture_look();
        let shown = self.themed(look.on(self.side_shown()), cx);
        if self.at == pages::TEXT {
            let sample = div().w_full().overflow_hidden().rounded_md().bg(shown.colors.base).text_color(shown.colors.text)
                .font_family(shown.font.clone()).text_size(unit(15.0 * shown.font_scale)).p(theme.space(Size::M))
                .child(div().child("浮屿 Fuyu  ·  09:41  ·  86%  ·  Aa 0123456789"))
                .child(div().truncate().child("下载即将完成，点击查看文件  ·  Download almost complete, click to view the file"));
            let family = shown.font.to_string();
            sheet = sheet.child(sample);
            row = row.child(Text::plain("font-reading", format!("{family}  ·  {:.0}%", shown.font_scale * 100.0)).size(Size::S));
            if let Some(fonts) = self.appearance.fonts()
                && look.font.as_ref().is_some_and(|font| !fonts.contains(font))
            {
                sheet = sheet.child(Text::plain("font-missing", say(("未找到所选字体，系统将使用替代字体", "Selected font unavailable. A fallback will be used."), lang)).paint(Tone::Warn));
            }
        } else {
            let wall = cx.weak_entity();
            let choices = [("桌面壁纸", "Wallpaper"), ("浅色背景", "Light backdrop"), ("深色背景", "Dark backdrop"), ("多色背景", "Pattern")];
            row = row.child(Button::new("sample-wall", say(choices[self.stage.backdrop], lang)).icon("refresh-cw").size(Size::S)
                .on_press(move |_, cx| {
                    let _ = wall.update(cx, |this, cx| {
                        this.stage.backdrop = (this.stage.backdrop + 1) % choices.len();
                        cx.notify();
                    });
                }));
            if self.at == crate::pages::LOOK {
                let reset = cx.weak_entity();
                row = row.child(Button::new("reset-dress", say(("恢复默认外观", "Reset appearance"), lang))
                    .size(Size::S).disabled(self.stage.pending_edits > 0)
                    .confirm(say(("重置三种状态，保留字体", "Reset all states, keep font"), lang))
                    .on_press(move |window, cx| {
                        let _ = reset.update(cx, |this, cx| this.reset_dress(window, cx));
                    }));
                let states = [
                    (Side::Closed, ("收起", "Closed"), Some(&look.when_closed)),
                    (Side::Peek, ("浮笺", "Glance"), Some(&look.when_peek)),
                    (Side::Open, ("展开", "Open"), None),
                ];
                let samples = states.into_iter().map(|(side, name, changes)| {
                    let own = look.on(side);
                    let colors = self.themed(own.clone(), cx).colors;
                    let follows = changes.map(|values| {
                        let count = values.keys().filter(|key| app_shell_core::settings::APART.contains(&key.as_str())).count();
                        match (lang, count) {
                            (Lang::Zh, 0) => "跟随展开".to_owned(),
                            (Lang::En, 0) => "Follows open".to_owned(),
                            (Lang::Zh, n) => format!("单独设置 {n} 项"),
                            (Lang::En, n) => format!("{n} overrides"),
                        }
                    }).unwrap_or_else(|| say(("基础外观", "Base style"), lang).to_string());
                    let title = say(name, lang);
                    let material = super::super::themes::Dress::Material(own.material()).name(lang);
                    div().flex_1().min_w_0().flex().flex_col().gap(theme.space(Size::Xs))
                        .child(div().w_full().rounded_md().bg(colors.base).text_color(colors.text).p(theme.space(Size::S))
                            .flex().items_center().gap(theme.space(Size::Xs))
                            .child(div().flex_none().size(unit(8.0)).rounded_full().bg(colors.accent))
                            .child(div().min_w_0().truncate().child(title)))
                        .child(div().truncate().child(material))
                        .child(div().truncate().text_color(theme.colors.dim).child(follows))
                });
                sheet = sheet.child(div().w_full().flex().gap(theme.space(Size::S)).children(samples));
            }
            if look.idle_dim && self.at == pages::MATERIAL {
                let idle = cx.weak_entity();
                let dim = self.stage.dimmed;
                row = row.child(Button::new("sample-idle", say(if dim { ("结束闲置", "End idle") } else { ("模拟闲置", "Simulate idle") }, lang))
                    .size(Size::S).on_press(move |window, cx| {
                        let _ = idle.update(cx, |this, cx| {
                            if !dim {
                                this.show_stage(false, window, cx);
                                this.fill(window, cx);
                            }
                            this.stage.dimmed = !dim;
                            cx.notify();
                        });
                    }));
            }
            if look.island_opacity < 0.4 || app_kit::contrast(shown.colors.text, shown.colors.base) < 4.5 {
                sheet = sheet.child(Text::plain("contrast-warning", say(("当前文字可能难以辨认，请检查实际壁纸上的效果", "Text may be hard to read. Check it against your wallpaper."), lang)).paint(Tone::Warn).lines(2));
            }
        }
        Some(sheet.child(row).into_any_element())
    }
}
