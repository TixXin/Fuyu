use std::collections::BTreeMap;

use app_kit::Lang;
use app_shell_ui::{Island, Word};
use gpui::{
    App, AppContext, Bounds, InputEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point, Role, ScrollDelta,
    ScrollEvent, SharedString, WindowHandle, accesskit, point, px,
};

use crate::{Done, fake::ProbeHost};

#[derive(Clone, Copy, Debug)]
pub struct BoxRect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl BoxRect {
    pub fn from_bounds(bounds: Bounds<Pixels>) -> Self {
        let left = f32::from(bounds.origin.x);
        let top = f32::from(bounds.origin.y);
        Self {
            left,
            top,
            right: left + f32::from(bounds.size.width),
            bottom: top + f32::from(bounds.size.height),
        }
    }

    pub fn from_a11y(rect: accesskit::Rect, scale: f64) -> Self {
        Self {
            left: (rect.x0 / scale) as f32,
            top: (rect.y0 / scale) as f32,
            right: (rect.x1 / scale) as f32,
            bottom: (rect.y1 / scale) as f32,
        }
    }

    pub fn width(self) -> f32 {
        self.right - self.left
    }

    pub fn height(self) -> f32 {
        self.bottom - self.top
    }

    pub fn center(self) -> Point<Pixels> {
        point(
            px((self.left + self.right) / 2.0),
            px((self.top + self.bottom) / 2.0),
        )
    }

    pub fn intersects(self, other: Self) -> bool {
        self.left < other.right
            && self.right > other.left
            && self.top < other.bottom
            && self.bottom > other.top
    }

    pub fn inside_x(self, container: Self) -> bool {
        self.left >= container.left - 0.5 && self.right <= container.right + 0.5
    }
}

#[derive(Clone, Debug)]
pub struct A11yNodeInfo {
    pub role: Role,
    pub label: String,
    pub rect: Option<BoxRect>,
}

#[derive(Clone, Debug)]
pub struct TreeSnapshot {
    pub available: bool,
    pub focus_label: Option<String>,
    pub nodes: Vec<A11yNodeInfo>,
}

impl TreeSnapshot {
    pub fn find_label(&self, label: &str) -> Option<&A11yNodeInfo> {
        self.nodes.iter().find(|node| node.label == label)
    }

    pub fn find_role_label(&self, role: Role, label: &str) -> Option<&A11yNodeInfo> {
        self.nodes
            .iter()
            .find(|node| node.role == role && node.label == label)
    }
}

pub fn draw(island: &WindowHandle<Island>, cx: &mut App) -> Done<()> {
    cx.update_window((*island).into(), |_, window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    })?;
    Ok(())
}

pub fn snapshot_a11y(island: &WindowHandle<Island>, cx: &mut App) -> Done<TreeSnapshot> {
    let snap = cx.update_window((*island).into(), |_, window, _| {
        let scale = f64::from(window.scale_factor());
        let Some(tree) = window.last_a11y_tree_update() else {
            return TreeSnapshot {
                available: false,
                focus_label: None,
                nodes: Vec::new(),
            };
        };
        let mut focus_label = None;
        let mut nodes = Vec::with_capacity(tree.nodes.len());
        for (id, node) in &tree.nodes {
            let label = node.label().unwrap_or_default().to_owned();
            if *id == tree.focus {
                focus_label = (!label.is_empty()).then(|| label.clone());
            }
            nodes.push(A11yNodeInfo {
                role: node.role(),
                label,
                rect: node.bounds().map(|rect| BoxRect::from_a11y(rect, scale)),
            });
        }
        TreeSnapshot {
            available: true,
            focus_label,
            nodes,
        }
    })?;
    Ok(snap)
}

pub fn click_at(island: &WindowHandle<Island>, at: Point<Pixels>, cx: &mut App) -> Done<()> {
    cx.update_window((*island).into(), |_, window, cx| {
        window.dispatch_event(
            PlatformInput::MouseMove(MouseMoveEvent {
                position: at,
                ..MouseMoveEvent::default()
            }),
            cx,
        );
        window.dispatch_event(
            PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: at,
                modifiers: Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.dispatch_event(
            PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Left,
                position: at,
                modifiers: Modifiers::default(),
                click_count: 1,
            }),
            cx,
        );
    })?;
    draw(island, cx)
}

pub fn scroll_at(
    island: &WindowHandle<Island>,
    at: Point<Pixels>,
    delta_y: f32,
    cx: &mut App,
) -> Done<()> {
    cx.update_window((*island).into(), |_, window, cx| {
        window.dispatch_event(
            PlatformInput::MouseMove(MouseMoveEvent {
                position: at,
                ..MouseMoveEvent::default()
            }),
            cx,
        );
        window.dispatch_event(
            ScrollEvent {
                position: at,
                delta: ScrollDelta::Pixels(point(px(0.0), px(delta_y))),
                ..ScrollEvent::default()
            }
            .to_platform_input(),
            cx,
        );
    })?;
    draw(island, cx)
}

pub fn send_key(island: &WindowHandle<Island>, key: &'static str, cx: &mut App) -> Done<()> {
    let stroke = Keystroke::parse(key).map_err(|_| format!("invalid keystroke {key}"))?;
    cx.update_window((*island).into(), |_, window, cx| {
        window.dispatch_keystroke(stroke.clone(), cx);
        window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke: stroke }), cx);
    })?;
    draw(island, cx)
}

#[derive(Clone, Debug)]
pub struct LayoutReport {
    pub panel: Option<BoxRect>,
    pub a11y_available: bool,
    pub missing_metrics: &'static str,
    pub headers: BTreeMap<SharedString, BoxRect>,
    pub more_pages: Option<BoxRect>,
    pub more_actions: Option<BoxRect>,
    pub fresh_settings: Option<BoxRect>,
    pub settings: Option<BoxRect>,
    pub tuck: Option<BoxRect>,
    pub fold: Option<BoxRect>,
    pub remaining_gap: Option<f32>,
    pub room_after_headers: Option<f32>,
    pub right_overflow: Option<f32>,
    pub squeezed_controls: Vec<String>,
    pub notch_intrusions: Vec<String>,
    pub more_distance: Option<f32>,
    pub focus_label: Option<String>,
}

pub fn inspect_layout(
    island: &WindowHandle<Island>,
    host: &ProbeHost,
    lang: Lang,
    notch: Option<(f32, f32)>,
    cx: &mut App,
) -> Done<LayoutReport> {
    host.clear_drawn_bounds();
    draw(island, cx)?;
    let panel = island
        .update(cx, |island, _, _| island.outline_drawn())?
        .map(BoxRect::from_bounds);
    let headers: BTreeMap<SharedString, BoxRect> = host
        .drawn_bounds()
        .into_iter()
        .map(|(key, bounds)| (key, BoxRect::from_bounds(bounds)))
        .collect();
    let tree = snapshot_a11y(island, cx)?;
    let lookup = |word: Word| {
        tree.find_role_label(Role::Button, word.text(lang))
            .or_else(|| tree.find_label(word.text(lang)))
            .and_then(|node| node.rect)
    };
    let more_pages = lookup(Word::MorePages);
    let more_actions = lookup(Word::MoreHeaders);
    let fresh_settings = lookup(Word::FreshSettings);
    let settings = lookup(Word::Settings);
    let tuck = lookup(Word::Tuck);
    let fold = lookup(Word::Fold);
    let tabs_right = tree
        .nodes
        .iter()
        .filter(|node| {
            node.role == Role::Tab
                || (node.role == Role::Button && node.label == Word::MorePages.text(lang))
        })
        .filter_map(|node| node.rect.map(|rect| rect.right))
        .reduce(f32::max);
    let right_leftmost = headers
        .values()
        .copied()
        .filter(|rect| panel.is_none_or(|box_rect| rect.top < box_rect.top + 46.0))
        .chain([more_actions, fresh_settings, settings, tuck, fold].into_iter().flatten())
        .map(|rect| rect.left)
        .reduce(f32::min);
    let remaining_gap = tabs_right.zip(right_leftmost).map(|(left, right)| right - left);
    let header_right_max = headers
        .values()
        .copied()
        .filter(|rect| panel.is_none_or(|box_rect| rect.top < box_rect.top + 46.0) && rect.width() > 0.0)
        .map(|rect| rect.right)
        .reduce(f32::max);
    let room_after_headers = panel
        .zip(header_right_max)
        .map(|(box_rect, max_r)| (box_rect.right - 20.0) - max_r);
    let right_max = headers
        .values()
        .copied()
        .filter(|rect| panel.is_none_or(|box_rect| rect.top < box_rect.top + 46.0))
        .chain([more_actions, fresh_settings, settings, tuck, fold].into_iter().flatten())
        .map(|rect| rect.right)
        .reduce(f32::max);
    let right_overflow = panel.zip(right_max).and_then(|(box_rect, max_r)| {
        let delta = max_r - box_rect.right;
        (tree.available || delta > 0.0).then_some(delta)
    });
    let missing_metrics = if tree.available {
        "none"
    } else {
        "a11y_tree(hidden_win32_no_uia):tabs,more_pages,more_actions,fresh_settings,settings,tuck,fold,focus"
    };
    let mut squeezed_controls = Vec::new();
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
                squeezed_controls.push(format!("{name}@{:.1}..{:.1}", rect.left, rect.right));
            }
        }
        for (key, rect) in &headers {
            if rect.top < panel_box.top + 46.0 && !rect.inside_x(panel_box) {
                squeezed_controls.push(format!("{key}@{:.1}..{:.1}", rect.left, rect.right));
            }
        }
    }
    let mut notch_intrusions = Vec::new();
    if let (Some(panel_box), Some((nw, nh))) = (panel, notch) {
        let mid = (panel_box.left + panel_box.right) / 2.0;
        let camera = BoxRect {
            left: mid - nw / 2.0,
            top: panel_box.top,
            right: mid + nw / 2.0,
            bottom: panel_box.top + nh,
        };
        for (key, rect) in &headers {
            if rect.intersects(camera) {
                notch_intrusions.push(format!("{key}@{:.1}..{:.1}", rect.left, rect.right));
            }
        }
        for node in &tree.nodes {
            if matches!(node.role, Role::Button | Role::Tab)
                && !node.label.is_empty()
                && node.label != Word::Open.text(lang)
                && let Some(rect) = node.rect
                && rect.intersects(camera)
            {
                notch_intrusions.push(format!("{}@{:.1}..{:.1}", node.label, rect.left, rect.right));
            }
        }
    }
    let more_distance = more_pages
        .zip(more_actions)
        .map(|(pages_box, actions_box)| actions_box.left - pages_box.right);
    Ok(LayoutReport {
        panel,
        a11y_available: tree.available,
        missing_metrics,
        headers,
        more_pages,
        more_actions,
        fresh_settings,
        settings,
        tuck,
        fold,
        remaining_gap,
        room_after_headers,
        right_overflow,
        squeezed_controls,
        notch_intrusions,
        more_distance,
        focus_label: tree.focus_label,
    })
}

pub fn format_rect(rect: Option<BoxRect>) -> String {
    match rect {
        Some(box_rect) => format!(
            "{:.1},{:.1}({:.1}x{:.1})",
            box_rect.left,
            box_rect.top,
            box_rect.width(),
            box_rect.height()
        ),
        None => "none".to_owned(),
    }
}
