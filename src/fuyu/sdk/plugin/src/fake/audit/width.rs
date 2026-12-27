use fuyu_view::{BadgeKind, Button, IconSource, Node, ProgressStyle, Size, Sound, Stack, WaveStyle};

use super::copy::is_han;

pub(super) const NARROW_CONTENT_PX: usize = 440;
const BUTTON_PADDING_PX: usize = 24;
const ICON_PX: usize = 20;

fn is_wide_char(c: char) -> bool {
    is_han(c)
        || matches!(
            c,
            '\u{1100}'..='\u{115F}'
                | '\u{2600}'..='\u{27BF}'
                | '\u{2E80}'..='\u{33FF}'
                | '\u{A960}'..='\u{A97C}'
                | '\u{AC00}'..='\u{D7FF}'
                | '\u{FE10}'..='\u{FE6F}'
                | '\u{FF01}'..='\u{FF60}'
                | '\u{FFE0}'..='\u{FFE6}'
                | '\u{1F300}'..='\u{1FAFF}'
        )
}

fn text_width(text: &str) -> usize {
    text.chars().map(|c| if is_wide_char(c) { 13 } else { 7 }).sum()
}

fn gap_width(size: Size) -> usize {
    match size {
        Size::None => 0,
        Size::Xs => 4,
        Size::S => 6,
        Size::M => 8,
        Size::L => 12,
        Size::Xl => 16,
        _ => 8,
    }
}

fn control_height(size: Size) -> usize {
    match size {
        Size::Xs => 22,
        Size::S => 24,
        Size::None | Size::M => 28,
        Size::L => 32,
        Size::Xl => 36,
        _ => 28,
    }
}

fn key_caps_width(keys: &str) -> usize {
    let parts: Vec<&str> = keys.split('+').map(str::trim).filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        0
    } else {
        parts.iter().map(|p| (8 + text_width(p)).max(17)).sum::<usize>() + (parts.len() - 1) * 3
    }
}

fn badge_width(kind: &BadgeKind) -> usize {
    match kind {
        BadgeKind::Text(t) => (10 + text_width(t)).max(17),
        BadgeKind::Count(n) => {
            let shown = if *n > 99 { "99+".into() } else { n.to_string() };
            (10 + text_width(&shown)).max(17)
        }
        BadgeKind::Dot => 7,
        BadgeKind::Key(k) => key_caps_width(k),
        _ => 0,
    }
}

fn button_width(b: &Button) -> usize {
    if b.label.trim().is_empty() {
        return control_height(b.size);
    }
    let icon = if b.icon.is_some() || b.busy { ICON_PX } else { 0 };
    let shortcut = if b.shortcut.is_empty() { 0 } else { key_caps_width(&b.shortcut) + 5 };
    BUTTON_PADDING_PX + text_width(&b.label) + icon + shortcut
}

fn node_min_width(node: &Node) -> usize {
    match node {
        Node::Button(b) => button_width(b),
        Node::Menu(m) if m.label.trim().is_empty() => control_height(m.size),
        Node::Menu(m) => BUTTON_PADDING_PX + ICON_PX + text_width(&m.label),
        Node::Badge(b) => badge_width(&b.kind),
        Node::Icon(_) => ICON_PX,
        Node::TimeText(_) => 35,
        Node::Toggle(t) => 58 + text_width(&t.label),
        Node::Tabs(tabs) => {
            let ws: Vec<usize> = tabs
                .items
                .iter()
                .map(|t| {
                    let cnt = t.count.filter(|n| *n > 0).map_or(0, |n| 5 + badge_width(&BadgeKind::Count(n)));
                    20 + text_width(&t.label) + cnt + if t.dot { 12 } else { 0 }
                })
                .collect();
            let all = ws.iter().sum::<usize>() + ws.len().saturating_sub(1) * 2;
            all.min(ws.iter().copied().max().unwrap_or(0) + if ws.len() > 1 { 34 } else { 0 })
        }
        Node::Choice(c) if c.cards => {
            c.options.iter().map(|o| if o.icon.is_some() { 68 } else { 40 }).max().unwrap_or(0)
        }
        Node::Choice(c) => c
            .options
            .iter()
            .map(|o| {
                20 + text_width(&o.label)
                    + if o.icon.is_some() { ICON_PX } else { 0 }
                    + if c.multiple { 17 } else { 0 }
            })
            .max()
            .unwrap_or(0),
        Node::Select(_) => 72,
        Node::Slider(s) => if s.clock { 112 } else { 68 },
        Node::Image(img) => img.width as usize,
        Node::Progress(p) if p.style == ProgressStyle::Ring => match p.size {
            Size::None | Size::Xs => 16,
            Size::S => 24,
            Size::M => 40,
            Size::L => 72,
            Size::Xl => 128,
            _ => 40,
        },
        Node::Waveform(w) => match (&w.sound, w.style) {
            (_, Some(WaveStyle::Bars(n))) if n > 0 => usize::from(n) * 5 - 2,
            (Sound::Live(_), None) => 23,
            _ => 0,
        },
        Node::Popover(p) => node_min_width(&p.trigger),
        Node::Empty(e) => e.action.as_deref().map_or(0, button_width),
        Node::Stack(s) => {
            let pad = if s.padded { 24 } else { 0 };
            if is_unwrapped_row(s) {
                pad + row_estimated_width(s).0
            } else {
                pad + s
                    .children
                    .iter()
                    .filter(|c| !matches!(c, Node::Toast(_)))
                    .map(node_min_width)
                    .max()
                    .unwrap_or(0)
            }
        }
        _ => 0,
    }
}

pub(super) fn is_unwrapped_row(s: &Stack) -> bool {
    s.across && !s.wrap && (s.narrow == 0 || s.narrow as usize <= NARROW_CONTENT_PX)
}

fn short_node_label(node: &Node) -> String {
    match node {
        Node::Button(b) => format!("按钮\"{}\"", button_title(b)),
        Node::Menu(m) => format!("菜单\"{}\"", if m.label.is_empty() { &m.name } else { &m.label }),
        Node::Badge(b) => match &b.kind {
            BadgeKind::Text(t) => format!("徽标\"{t}\""),
            BadgeKind::Count(n) => format!("徽标({n})"),
            BadgeKind::Dot => "圆点徽标".into(),
            BadgeKind::Key(k) => format!("按键徽标\"{k}\""),
            _ => String::new(),
        },
        Node::Icon(i) => format!("图标({})", icon_desc(&i.source)),
        Node::TimeText(_) => "时间文字".into(),
        Node::Toggle(t) => format!("开关\"{}\"", t.label),
        Node::Tabs(_) => "标签条".into(),
        Node::Choice(c) => format!("选项组\"{}\"", c.name),
        Node::Select(s) => format!("下拉\"{}\"", s.name),
        Node::Slider(s) => format!("滑条\"{}\"", s.name),
        Node::Image(i) => format!("图片\"{}\"", i.name),
        Node::Progress(p) => format!("进度\"{}\"", p.name),
        Node::Waveform(w) => format!("波形\"{}\"", w.name),
        Node::Popover(p) => format!("弹层\"{}\"", p.name),
        Node::Stack(s) if !s.title.is_empty() => format!("区块\"{}\"", s.title),
        Node::Stack(_) => "子区块".into(),
        _ => "节点".into(),
    }
}

pub(super) fn row_estimated_width(stack: &Stack) -> (usize, Vec<String>) {
    let visible: Vec<&Node> = stack.children.iter().filter(|c| !matches!(c, Node::Toast(_))).collect();
    let gaps = visible.len().saturating_sub(1) * gap_width(stack.gap);
    let mut sum = gaps;
    let mut parts = Vec::new();
    for child in &visible {
        let w = node_min_width(child);
        sum += w;
        if w > 0 {
            parts.push(format!("{}={w}px", short_node_label(child)));
        }
    }
    if gaps > 0 {
        parts.push(format!("间隔={gaps}px"));
    }
    (sum, parts)
}

pub(super) fn button_title(b: &Button) -> String {
    if !b.label.trim().is_empty() {
        b.label.clone()
    } else if !b.name.trim().is_empty() {
        b.name.clone()
    } else {
        b.icon.as_ref().map_or_else(|| "无名".into(), icon_desc)
    }
}

pub(super) fn icon_desc(source: &IconSource) -> String {
    let (IconSource::Name(s)
    | IconSource::Emoji(s)
    | IconSource::Asset(s)
    | IconSource::FileType(s)
    | IconSource::Swatch(s)) = source else { return String::new() };
    s.clone()
}
