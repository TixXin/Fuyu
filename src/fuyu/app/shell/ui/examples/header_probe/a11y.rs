use std::{collections::BTreeMap, rc::Rc, time::Duration};

use app_kit::{Lang, Theme, install};
use app_shell_core::{
    arbiter::desk::{Desk, Wishes},
    open::{collapse::CollapseMode, session::OpenedBy},
    pages::size::PanelSize,
    place::Notch,
    settings::{IslandForm, IslandSettings},
};
use app_shell_ui::{Face, Island, PageEntry, Room, Word};
use gpui::{
    KeyUpEvent, Keystroke, Modifiers, MouseButton, Pixels, Point, Role, ScrollDelta, ScrollEvent,
    SharedString, TestAppContext, VisualTestContext, accesskit, point, px, size,
};

use crate::{
    cases::{Case, Flow},
    fake::{ControlKind, PAGE_WITH_ACTIONS, PAGE_WITHOUT_ACTIONS, ProbeHost, pages_for},
    inspect::{BoxRect, format_rect},
};

const CANVAS_W: f64 = 920.0;
const CANVAS_H: f64 = 460.0;
const NOTCH_W: f64 = 200.0;
const NOTCH_H: f64 = 34.0;

#[derive(Clone, Debug)]
pub struct A11yLayout {
    pub panel: Option<BoxRect>,
    pub tab_count: usize,
    pub tabs_right: Option<f32>,
    pub more_pages: Option<BoxRect>,
    pub more_actions: Option<BoxRect>,
    pub fresh_settings: Option<BoxRect>,
    pub settings: Option<BoxRect>,
    pub tuck: Option<BoxRect>,
    pub fold: Option<BoxRect>,
    pub dialog: Option<BoxRect>,
    pub headers: BTreeMap<SharedString, BoxRect>,
    pub remaining_gap: Option<f32>,
    pub right_overflow: Option<f32>,
    pub more_distance: Option<f32>,
    pub squeezed: Vec<String>,
    pub notch_hits: Vec<String>,
    pub focus_label: Option<String>,
    pub focus_role: Option<Role>,
}

fn settings_for(width: f64, height: f64, notch: bool, pages: &[PageEntry]) -> IslandSettings {
    let mut settings = IslandSettings {
        collapse: CollapseMode::Manual,
        form: if notch { IslandForm::Notch } else { IslandForm::Top },
        panel: PanelSize {
            width,
            height: height.max(320.0),
        },
        ..IslandSettings::default()
    };
    for page in pages {
        settings
            .page_sizes
            .insert(page.key.to_string(), PanelSize { width, height });
    }
    settings
}

struct A11yBench<'a> {
    island: gpui::Entity<Island>,
    host: Rc<ProbeHost>,
    cx: &'a mut VisualTestContext,
    lang: Lang,
    notch: Option<Notch>,
}

impl A11yBench<'_> {
    fn redraw(&mut self) {
        self.cx.update(|window, _| window.refresh());
        self.cx.run_until_parked();
    }

    fn wait(&mut self, ms: u64) {
        self.cx.executor().advance_clock(Duration::from_millis(ms));
        self.cx.run_until_parked();
        self.redraw();
    }

    fn click(&mut self, at: Point<Pixels>) {
        self.cx.simulate_mouse_move(at, None, Modifiers::default());
        self.cx.simulate_click(at, Modifiers::default());
        self.cx.run_until_parked();
        self.redraw();
    }

    fn wheel(&mut self, at: Point<Pixels>, delta_y: f32) {
        self.cx.simulate_mouse_move(at, None, Modifiers::default());
        self.cx.simulate_event(ScrollEvent {
            position: at,
            delta: ScrollDelta::Pixels(point(px(0.0), px(delta_y))),
            ..ScrollEvent::default()
        });
        self.cx.run_until_parked();
        self.redraw();
    }

    fn press_key(&mut self, key: &'static str) {
        self.cx.simulate_keystrokes(key);
        if let Ok(keystroke) = Keystroke::parse(key) {
            self.cx.simulate_event(KeyUpEvent { keystroke });
        }
        self.cx.run_until_parked();
        self.redraw();
    }

    fn tree(&mut self) -> (f64, Option<accesskit::TreeUpdate>) {
        self.redraw();
        self.cx.update(|window, _| {
            (
                f64::from(window.scale_factor()),
                window.last_a11y_tree_update().cloned(),
            )
        })
    }

    fn inspect(&mut self) -> A11yLayout {
        self.host.clear_drawn_bounds();
        let (scale, tree) = self.tree();
        let panel = self
            .cx
            .update(|_, cx| self.island.read(cx).outline_drawn())
            .map(BoxRect::from_bounds);
        let headers: BTreeMap<SharedString, BoxRect> = self
            .host
            .drawn_bounds()
            .into_iter()
            .map(|(key, bounds)| (key, BoxRect::from_bounds(bounds)))
            .collect();
        let mut focus_label = None;
        let mut focus_role = None;
        let mut nodes: Vec<(Role, String, Option<BoxRect>)> = Vec::new();
        if let Some(tree) = tree {
            for (id, node) in &tree.nodes {
                let label = node.label().unwrap_or_default().to_owned();
                let rect = node.bounds().map(|rect| BoxRect::from_a11y(rect, scale));
                if *id == tree.focus {
                    focus_label = (!label.is_empty()).then(|| label.clone());
                    focus_role = Some(node.role());
                }
                nodes.push((node.role(), label, rect));
            }
        }
        let find_btn = |word: Word| {
            let text = word.text(self.lang);
            nodes
                .iter()
                .find(|(role, label, _)| *role == Role::Button && label == text)
                .and_then(|(_, _, rect)| *rect)
        };
        let more_pages = find_btn(Word::MorePages);
        let more_actions = find_btn(Word::MoreHeaders);
        let fresh_settings = find_btn(Word::FreshSettings);
        let settings = find_btn(Word::Settings);
        let tuck = find_btn(Word::Tuck);
        let fold = find_btn(Word::Fold);
        let dialog = nodes
            .iter()
            .find(|(role, label, _)| *role == Role::Dialog && label == Word::MoreHeaders.text(self.lang))
            .and_then(|(_, _, rect)| *rect);
        let tab_count = nodes.iter().filter(|(role, _, _)| *role == Role::Tab).count();
        let tabs_right = nodes
            .iter()
            .filter(|(role, label, _)| {
                *role == Role::Tab
                    || (*role == Role::Button && label == Word::MorePages.text(self.lang))
            })
            .filter_map(|(_, _, rect)| rect.map(|box_rect| box_rect.right))
            .reduce(f32::max);
        let inline_headers: Vec<(&SharedString, BoxRect)> = headers
            .iter()
            .filter(|(_, rect)| panel.is_none_or(|box_rect| rect.top < box_rect.top + 46.0))
            .map(|(key, rect)| (key, *rect))
            .collect();
        let right_leftmost = inline_headers
            .iter()
            .map(|(_, rect)| rect.left)
            .chain([more_actions, fresh_settings, settings, tuck, fold].into_iter().flatten().map(|rect| rect.left))
            .reduce(f32::min);
        let remaining_gap = tabs_right.zip(right_leftmost).map(|(l, r)| r - l);
        let right_max = inline_headers
            .iter()
            .map(|(_, rect)| rect.right)
            .chain([more_actions, fresh_settings, settings, tuck, fold].into_iter().flatten().map(|rect| rect.right))
            .reduce(f32::max);
        let right_overflow = panel.zip(right_max).map(|(box_rect, max_r)| max_r - box_rect.right);
        let more_distance = more_pages
            .zip(more_actions)
            .map(|(pages_box, actions_box)| actions_box.left - pages_box.right);
        let mut squeezed = Vec::new();
        if let Some(panel_box) = panel {
            for (name, rect) in [
                ("more-actions", more_actions),
                ("fresh-settings", fresh_settings),
                ("settings", settings),
                ("tuck", tuck),
                ("fold", fold),
            ] {
                if let Some(rect) = rect
                    && !rect.inside_x(panel_box)
                {
                    squeezed.push(format!("{name}@{:.1}..{:.1}", rect.left, rect.right));
                }
            }
            for (key, rect) in &inline_headers {
                if !rect.inside_x(panel_box) {
                    squeezed.push(format!("{key}@{:.1}..{:.1}", rect.left, rect.right));
                }
            }
        }
        let mut notch_hits = Vec::new();
        if let (Some(panel_box), Some(notch)) = (panel, self.notch) {
            let mid = (panel_box.left + panel_box.right) / 2.0;
            let camera = BoxRect {
                left: mid - (notch.width as f32) / 2.0,
                top: panel_box.top,
                right: mid + (notch.width as f32) / 2.0,
                bottom: panel_box.top + (notch.height as f32),
            };
            for (key, rect) in &inline_headers {
                if rect.intersects(camera) {
                    notch_hits.push(format!("{key}@{:.1}..{:.1}", rect.left, rect.right));
                }
            }
            for (role, label, rect) in &nodes {
                if matches!(role, Role::Button | Role::Tab)
                    && !label.is_empty()
                    && label != Word::Open.text(self.lang)
                    && let Some(rect) = rect
                    && rect.intersects(camera)
                {
                    notch_hits.push(format!("{label}@{:.1}..{:.1}", rect.left, rect.right));
                }
            }
        }
        A11yLayout {
            panel,
            tab_count,
            tabs_right,
            more_pages,
            more_actions,
            fresh_settings,
            settings,
            tuck,
            fold,
            dialog,
            headers,
            remaining_gap,
            right_overflow,
            more_distance,
            squeezed,
            notch_hits,
            focus_label,
            focus_role,
        }
    }

    fn face(&mut self) -> Face {
        self.cx.update(|_, cx| self.island.read(cx).face())
    }

    fn test_settings_and_fold_clickable(
        &mut self,
        layout: &A11yLayout,
        reopen_page: &'static str,
    ) -> (bool, bool) {
        let before_settings = self.host.settings_clicks.get();
        let mut settings_ok = false;
        if let (Some(panel), Some(btn)) = (layout.panel, layout.settings) {
            let c = btn.center();
            let x = f32::from(c.x);
            if x > panel.left && x < panel.right {
                self.click(c);
                settings_ok = self.host.settings_clicks.get() > before_settings;
            }
        }
        let mut fold_ok = false;
        if let (Some(panel), Some(btn)) = (layout.panel, layout.fold) {
            let c = btn.center();
            let x = f32::from(c.x);
            if x > panel.left && x < panel.right {
                self.click(c);
                self.wait(100);
                fold_ok = self.face() == Face::Bar;
                if fold_ok {
                    let island = self.island.clone();
                    self.cx.update(|window, cx| {
                        island.update(cx, |island, cx| {
                            island.open_at(Some(reopen_page), OpenedBy::Click, window, cx);
                        });
                    });
                    self.wait(1_000);
                }
            }
        }
        (settings_ok, fold_ok)
    }

    fn test_inline_clicks(&mut self, layout: &A11yLayout) -> (Vec<SharedString>, Vec<(SharedString, SharedString)>, usize) {
        self.host.clear_activated();
        let Some(panel) = layout.panel else {
            return (Vec::new(), Vec::new(), 0);
        };
        let mut targets: Vec<(SharedString, BoxRect)> = layout
            .headers
            .iter()
            .filter(|(_, rect)| rect.top < panel.top + 46.0 && rect.width() > 0.0)
            .map(|(k, r)| (k.clone(), *r))
            .collect();
        targets.sort_by(|a, b| a.1.left.total_cmp(&b.1.left));
        let mut menu_dismiss_spurious = 0;
        for (key, rect) in targets {
            let c = rect.center();
            let x = f32::from(c.x);
            if x <= panel.left || x >= panel.right {
                continue;
            }
            let menu_tail = match self.host.action_spec(&key).map(|spec| &spec.kind) {
                Some(ControlKind::Menu { items, .. }) => items.last().map(|(_, zh, en)| {
                    if self.lang == Lang::Zh { *zh } else { *en }
                }),
                _ => None,
            };
            let before = self.host.activated().len();
            self.click(c);
            if let Some(tail_label) = menu_tail {
                self.press_key("escape");
                menu_dismiss_spurious += self.host.activated().len() - before;
                self.wait(300);
                self.click(c);
                let (scale, tree) = self.tree();
                let item_box = tree.and_then(|tree| {
                    tree.nodes.iter().find_map(|(_, node)| {
                        (node.role() == Role::MenuItem && node.label() == Some(tail_label))
                            .then(|| node.bounds().map(|bounds| BoxRect::from_a11y(bounds, scale)))
                            .flatten()
                    })
                });
                if let Some(item_rect) = item_box {
                    self.click(item_rect.center());
                } else {
                    self.press_key("escape");
                }
            }
        }
        let picks = self.host.log.borrow().menu_picks.clone();
        (self.host.activated(), picks, menu_dismiss_spurious)
    }

    fn test_esc_return_from_more(&mut self, layout: &A11yLayout) -> (bool, bool, Option<String>, Option<String>, usize) {
        let trigger_label = Word::MoreHeaders.text(self.lang);
        let Some(more_box) = layout.more_actions else {
            return (false, false, None, None, 0);
        };
        if let Some(panel) = layout.panel {
            let x = f32::from(more_box.center().x);
            if x <= panel.left || x >= panel.right {
                return (false, false, None, None, 0);
            }
        }
        self.cx.update(|window, _| window.activate_window());
        let before_acts = self.host.activated().len();
        let mut reached_by_tab = false;
        for _ in 0..40 {
            self.press_key("tab");
            let current = self.inspect();
            if current.focus_label.as_deref() == Some(trigger_label) {
                reached_by_tab = true;
                break;
            }
        }
        let kb_before = self.cx.update(|window, cx| window.focused(cx));
        self.wait(300);
        self.click(more_box.center());
        self.wait(100);
        self.press_key("escape");
        self.wait(300);
        let kb_after = self.cx.update(|window, cx| window.focused(cx));
        let kb_snap = self.inspect();
        let kb_returned = reached_by_tab && kb_before.is_some() && kb_after == kb_before;

        self.cx.update(|window, cx| window.blur(cx));
        self.redraw();
        let at = more_box.center();
        self.cx.simulate_mouse_move(at, None, Modifiers::default());
        self.cx
            .simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
        let mouse_before = self.cx.update(|window, cx| window.focused(cx));
        self.cx
            .simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
        self.wait(100);
        self.press_key("escape");
        self.wait(300);
        let mouse_after = self.cx.update(|window, cx| window.focused(cx));
        let mouse_snap = self.inspect();
        let mouse_returned = mouse_before.is_some()
            && mouse_after == mouse_before
            && mouse_snap.focus_label.as_deref() == Some(trigger_label);
        let spurious = self.host.activated().len() - before_acts;
        (
            kb_returned,
            mouse_returned,
            kb_snap.focus_label,
            mouse_snap.focus_label,
            spurious,
        )
    }
}

fn log_a11y(tag: &str, host: &ProbeHost, layout: &A11yLayout, extra: &str) {
    let header_boxes: Vec<String> = layout
        .headers
        .iter()
        .map(|(key, rect)| {
            format!(
                "{}={:.1},{:.1}({:.1}x{:.1})",
                key,
                rect.left,
                rect.top,
                rect.width(),
                rect.height()
            )
        })
        .collect();
    println!(
        "A11Y [{tag}] panel={} tabs={} tabs_r={:?} gap={:?} overflow={:?} more_dist={:?} seen_calls={} seen={:?} squeezed={:?} notch_hit={:?} focus=({:?},{:?}) btns[mp={} ma={} fs={} set={} tuck={} fold={}] headers=[{}] {extra}",
        format_rect(layout.panel),
        layout.tab_count,
        layout.tabs_right.map(|v| (v * 10.0).round() / 10.0),
        layout.remaining_gap.map(|v| (v * 10.0).round() / 10.0),
        layout.right_overflow.map(|v| (v * 10.0).round() / 10.0),
        layout.more_distance.map(|v| (v * 10.0).round() / 10.0),
        host.seen_call_count(),
        host.last_seen(),
        layout.squeezed,
        layout.notch_hits,
        layout.focus_role,
        layout.focus_label,
        format_rect(layout.more_pages),
        format_rect(layout.more_actions),
        format_rect(layout.fresh_settings),
        format_rect(layout.settings),
        format_rect(layout.tuck),
        format_rect(layout.fold),
        header_boxes.join(" "),
    );
}

pub fn probe_case(case: Case) {
    let mut cx = TestAppContext::single();
    let spec = case.style.spec();
    let lang = spec.lang;
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        install(Theme::new(&spec), cx);
    });
    let host = ProbeHost::new(lang, case.dataset);
    let pages = pages_for(lang, case.pages, Some(case.height));
    let settings = settings_for(case.width, case.height, case.notch, &pages);
    let entries = host.entries();
    let notch = case.notch.then_some(Notch::real(NOTCH_W, NOTCH_H));
    let given = Rc::clone(&host);
    let init_pages = pages.clone();
    let (island, vcx) = cx.add_window_view(move |window, cx| {
        let room = Room {
            width: CANVAS_W,
            height: CANVAS_H,
        };
        let mut island = Island::new(given, settings, Desk::new(Wishes::default(), []), room);
        island.set_notch(notch, cx);
        island.set_pages(init_pages, cx);
        island.set_headers(entries, cx);
        island.open_at(Some(PAGE_WITH_ACTIONS), OpenedBy::Click, window, cx);
        island
    });
    vcx.simulate_resize(size(px(CANVAS_W as f32), px(CANVAS_H as f32)));
    vcx.simulate_accessibility_activation();
    vcx.run_until_parked();
    let mut bench = A11yBench {
        island,
        host: Rc::clone(&host),
        cx: vcx,
        lang,
        notch,
    };
    bench.wait(300);

    let empty_layout = bench.inspect();
    let before_repeat = host.seen_call_count();
    for _ in 0..3 {
        bench.redraw();
    }
    let repeat_delta = host.seen_call_count() - before_repeat;
    let base_tag = format!("{}-{}-{}", case.style.name(), case.form_tag(), case.id);
    log_a11y(
        &format!("{base_tag}-empty"),
        &host,
        &empty_layout,
        &format!("repeat_delta={repeat_delta}"),
    );

    let delivered = host.deliver_pending();
    bench.wait(300);
    let loaded_layout = bench.inspect();
    let seen_calls_at_load = host.seen_call_count();
    let seen_at_load = host.last_seen();
    let (inline_clicked, menu_picks, menu_spurious) = bench.test_inline_clicks(&loaded_layout);
    let (settings_ok, fold_ok) =
        bench.test_settings_and_fold_clickable(&loaded_layout, PAGE_WITH_ACTIONS);
    log_a11y(
        &format!("{base_tag}-loaded"),
        &host,
        &loaded_layout,
        &format!(
            "seen_at_load={seen_calls_at_load}:{seen_at_load:?} delivered={delivered:?} settings_click={settings_ok} fold_click={fold_ok} inline_clicked={inline_clicked:?} menu_picks={menu_picks:?} menu_dismiss_spurious={menu_spurious}"
        ),
    );

    match case.flow {
        Flow::AsyncPair { .. } => {}
        Flow::OpenMore { scroll_bottom, .. } => {
            let (kb_esc, mouse_esc, kb_focus, mouse_focus, esc_spurious) =
                bench.test_esc_return_from_more(&loaded_layout);
            host.clear_activated();
            let mut tail_clicked = false;
            let last_key = host.actions.last().map(|action| SharedString::from(action.key));
            if let Some(more_box) = loaded_layout.more_actions
                && loaded_layout
                    .panel
                    .is_some_and(|panel| {
                        let x = f32::from(more_box.center().x);
                        x > panel.left && x < panel.right
                    })
            {
                let before_seen = host.last_seen().len();
                bench.wait(300);
                bench.click(more_box.center());
                bench.wait(100);
                let _ = host.deliver_pending();
                bench.wait(100);
                let more_open_ok = host.last_seen().len() > before_seen;
                let open_spurious = host.activated().len();
                let mut after_more = bench.inspect();
                if scroll_bottom && more_open_ok {
                    let spot = after_more
                        .dialog
                        .map(BoxRect::center)
                        .or_else(|| {
                            after_more.panel.and_then(|panel| {
                                after_more
                                    .headers
                                    .values()
                                    .find(|rect| {
                                        rect.top >= panel.top + 44.0
                                            && rect.bottom <= panel.bottom - 12.0
                                    })
                                    .map(|rect| rect.center())
                            })
                        });
                    if let Some(spot) = spot {
                        for _ in 0..12 {
                            bench.wheel(spot, -140.0);
                        }
                        bench.wait(100);
                        after_more = bench.inspect();
                    }
                }
                if let Some(last) = &last_key
                    && let Some(rect) = after_more.headers.get(last).copied()
                {
                    let inside_dialog = after_more.dialog.is_none_or(|dlg| {
                        let c = rect.center();
                        let y = f32::from(c.y);
                        y > dlg.top && y < dlg.bottom
                    });
                    let inside_panel = after_more.panel.is_some_and(|panel| {
                        let c = rect.center();
                        let x = f32::from(c.x);
                        let y = f32::from(c.y);
                        x > panel.left && x < panel.right && y > panel.top && y < panel.bottom
                    });
                    if inside_dialog && inside_panel {
                        bench.click(rect.center());
                        bench.wait(50);
                        tail_clicked = host.activated().contains(last);
                    }
                }
                log_a11y(
                    &format!("{base_tag}-more"),
                    &host,
                    &after_more,
                    &format!(
                        "more_open={more_open_ok} open_spurious={open_spurious} tail_key={last_key:?} tail_clicked={tail_clicked} esc_kb={kb_esc}({kb_focus:?}) esc_mouse={mouse_esc}({mouse_focus:?}) esc_spurious={esc_spurious}"
                    ),
                );
            } else {
                log_a11y(
                    &format!("{base_tag}-more-unreachable"),
                    &host,
                    &loaded_layout,
                    "more_actions_unreachable=true",
                );
            }
        }
        Flow::BothMoreButtons => {
            host.clear_activated();
            let seen_before_pages = host.seen_call_count();
            let mut pages_menu_ok = false;
            let mut pages_opened_actions_dialog = false;
            if let Some(mp) = loaded_layout.more_pages {
                bench.click(mp.center());
                bench.wait(50);
                let (_, tree) = bench.tree();
                if let Some(tree) = tree {
                    pages_menu_ok = tree.nodes.iter().any(|(_, node)| {
                        node.role() == Role::Menu
                            && node.label() == Some(Word::MorePages.text(lang))
                    });
                    pages_opened_actions_dialog = tree.nodes.iter().any(|(_, node)| {
                        node.role() == Role::Dialog
                            && node.label() == Some(Word::MoreHeaders.text(lang))
                    });
                }
                bench.press_key("escape");
                bench.wait(100);
            }
            let pages_seen_delta = host.seen_call_count() - seen_before_pages;
            let mut actions_dialog_ok = false;
            let mut actions_opened_pages_menu = false;
            if let Some(ma) = loaded_layout.more_actions {
                bench.click(ma.center());
                bench.wait(50);
                let (_, tree) = bench.tree();
                if let Some(tree) = tree {
                    actions_dialog_ok = tree.nodes.iter().any(|(_, node)| {
                        node.role() == Role::Dialog
                            && node.label() == Some(Word::MoreHeaders.text(lang))
                    });
                    actions_opened_pages_menu = tree.nodes.iter().any(|(_, node)| {
                        node.role() == Role::Menu
                            && node.label() == Some(Word::MorePages.text(lang))
                    });
                }
                bench.press_key("escape");
                bench.wait(100);
            }
            let spurious = host.activated().len();
            let after = bench.inspect();
            log_a11y(
                &format!("{base_tag}-both-more"),
                &host,
                &after,
                &format!(
                    "more_pages_menu={pages_menu_ok} pages_confused_actions={pages_opened_actions_dialog} pages_seen_delta={pages_seen_delta} more_actions_dialog={actions_dialog_ok} actions_confused_pages={actions_opened_pages_menu} spurious={spurious}"
                ),
            );
        }
        Flow::NarrowSwitchRestore { .. } => {
            host.load_all();
            let narrow_pages = pages_for(lang, case.pages, Some(240.0));
            let narrow_settings = settings_for(480.0, 240.0, case.notch, &narrow_pages);
            let island = bench.island.clone();
            bench.cx.update(|_, cx| {
                island.update(cx, |island, cx| island.set_settings(narrow_settings, cx));
            });
            bench.wait(1_000);
            let narrow_p1 = bench.inspect();
            log_a11y(
                &format!("{}-480x240-narrow-p1", case.style.name()),
                &host,
                &narrow_p1,
                "step=shrink-800-to-480",
            );

            bench.cx.update(|window, cx| {
                island.update(cx, |island, cx| {
                    island.go(PAGE_WITHOUT_ACTIONS, window, cx);
                });
            });
            bench.wait(300);
            let narrow_p2 = bench.inspect();
            let (set_p2, fold_p2) =
                bench.test_settings_and_fold_clickable(&narrow_p2, PAGE_WITHOUT_ACTIONS);
            log_a11y(
                &format!("{}-480x240-narrow-switch-p2", case.style.name()),
                &host,
                &narrow_p2,
                &format!("step=switch-p2-global-only settings_click={set_p2} fold_click={fold_p2}"),
            );

            let wide_settings = settings_for(800.0, 320.0, case.notch, &pages);
            bench.cx.update(|window, cx| {
                island.update(cx, |island, cx| {
                    island.set_settings(wide_settings, cx);
                    island.go(PAGE_WITH_ACTIONS, window, cx);
                });
            });
            bench.wait(1_000);
            let restored = bench.inspect();
            let (set_w, fold_w) =
                bench.test_settings_and_fold_clickable(&restored, PAGE_WITH_ACTIONS);
            log_a11y(
                &format!("{}-800x320-restore-wide-p1", case.style.name()),
                &host,
                &restored,
                &format!("step=restore-800-p1 settings_click={set_w} fold_click={fold_w}"),
            );
        }
    }
}
