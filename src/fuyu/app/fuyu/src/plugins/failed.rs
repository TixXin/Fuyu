use app_kit::{
    button::{Button, ButtonStyle},
    empty::{Empty, EmptyKind},
};
use app_shell_ui::Island;
use fuyu_api::Point;
use fuyu_view::{Action, Banner, Hover, Line, Node, Span, Tone, Trail, button, column, text};
use gpui::{AnyElement, Context, IntoElement, Window};

use super::bridge::{At, Bridge, Msg};

pub(super) const AGAIN: &str = "retry-view";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Issue {
    Unavailable,
    Invalid,
    Interrupted,
    Paused,
    Read,
    Write,
}

impl Issue {
    pub(super) fn automatic(self) -> bool {
        matches!(self, Self::Unavailable | Self::Invalid)
    }

    fn title(self, chinese: bool) -> &'static str {
        match (self, chinese) {
            (Self::Unavailable, true) => "插件没能加载画面",
            (Self::Unavailable, false) => "The plugin couldn’t load this view",
            (Self::Invalid, true) => "插件发来的画面无法显示",
            (Self::Invalid, false) => "Fuyu couldn’t display the plugin’s view",
            (Self::Interrupted, true) => "上次绘制中断",
            (Self::Interrupted, false) => "Drawing was interrupted last time",
            (Self::Paused, true) => "上次的页面内容无法显示",
            (Self::Paused, false) => "The previous page content couldn’t be displayed",
            (Self::Read, true) => "无法读取页面恢复记录",
            (Self::Read, false) => "Couldn’t read the page recovery record",
            (Self::Write, true) => "无法保存页面恢复记录",
            (Self::Write, false) => "Couldn’t save the page recovery record",
        }
    }

    fn hint(self, chinese: bool) -> &'static str {
        match (self, chinese) {
            (Self::Interrupted | Self::Paused, true) => "已暂停此页。点重试可再加载一次。",
            (Self::Interrupted | Self::Paused, false) => "This page is paused. Retry to load it once.",
            (Self::Read | Self::Write, true) => "请检查数据目录和磁盘空间后重试。",
            (Self::Read | Self::Write, false) => "Check the data folder and free disk space, then retry.",
            _ => hint(chinese),
        }
    }
}

fn retry(chinese: bool) -> &'static str {
    if chinese { "重试" } else { "Retry" }
}

fn hint(chinese: bool) -> &'static str {
    if chinese { "再试一次。如果还是不行，请检查插件更新。" }
    else { "Try again. If the problem continues, check for plugin updates." }
}

pub(super) trait Fallback {
    fn missing(chinese: bool) -> Self;
}

fn short(chinese: bool) -> &'static str {
    if chinese { "显示失败，点此重试" } else { "View failed. Retry" }
}

impl Fallback for Trail {
    fn missing(chinese: bool) -> Self {
        Self::new()
            .with_name(short(chinese).into())
            .with_text(retry(chinese).into())
            .with_icon(Some(fuyu_view::IconSource::Name("triangle-alert".into())))
            .with_tone(Tone::Warn)
            .with_on(Action::of(&AGAIN))
    }
}

impl Fallback for Line {
    fn missing(chinese: bool) -> Self {
        Self::new()
            .with_spans(vec![Span::new(short(chinese)).tone(Tone::Warn)])
            .with_on(Action::of(&AGAIN))
    }
}

impl Fallback for Hover {
    fn missing(chinese: bool) -> Self {
        Self::new()
            .with_title(short(chinese).into())
            .with_tone(Tone::Warn)
            .with_on(Action::of(&AGAIN))
    }
}

impl Bridge {
    pub(super) fn failed_tree(&self, at: &At, issue: Issue) -> Node {
        self.failed.borrow_mut().insert(at.clone());
        self.failure_node(at, issue)
    }

    pub(super) fn failure_node(&self, at: &At, issue: Issue) -> Node {
        let chinese = self.chinese.get();
        let again = button(retry(chinese)).on(AGAIN);
        if at.surface.point == Point::Header {
            return button(short(chinese)).on(AGAIN).into();
        }
        if at.surface.point == Point::Banner {
            return again.into();
        }
        let mut children = vec![Node::from(text(issue.title(chinese)).tone(Tone::Warn).bold())];
        if at.surface.point != Point::Widget {
            children.push(text(issue.hint(chinese)).dim().into());
        }
        children.push(again.primary().into());
        column(children).into()
    }

    pub(super) fn failed_banner(&self, at: &At) -> Banner {
        let chinese = self.chinese.get();
        Banner::new()
            .with_title(Issue::Invalid.title(chinese).into())
            .with_body(hint(chinese).into())
            .with_tone(Tone::Warn)
            .with_content(Some(Box::new(self.failed_tree(at, Issue::Invalid))))
    }

    pub(super) fn missing_page(&self, at: &At) -> AnyElement {
        let chinese = self.chinese.get();
        if !self.active(at) || self.refresh.borrow().loading(at) {
            let words = if chinese { "正在加载插件画面" } else { "Loading plugin view" };
            return Empty::new("loading-view", EmptyKind::Loading, words).into_any_element();
        }
        let (me, at) = (self.me.clone(), at.clone());
        let again = Button::new("retry-view", retry(chinese))
            .style(ButtonStyle::Primary)
            .on_press(move |_, cx| {
                if let Some(bridge) = me.upgrade() && bridge.active(&at) {
                    bridge.render(at.clone(), cx);
                }
            });
        Empty::new("missing-view", EmptyKind::Failed, Issue::Unavailable.title(chinese))
            .hint(hint(chinese)).action(again).into_any_element()
    }

    pub(super) fn retry_failed(&self, at: &At, action: &Action) -> bool {
        if !self.failed.borrow().contains(at) {
            return false;
        }
        if *action == Action::of(&AGAIN) {
            if matches!(at.surface.point, Point::Window | Point::Widget) {
                if let Some((page, _)) = self.face(at) {
                    self.tell_page_action(at, page.entity_id(), app_render::Event::Act(fuyu_api::UserAct::new(action.clone())));
                }
            } else {
                drop(self.inbox.unbounded_send(Msg::RetryView(at.clone())));
            }
        }
        true
    }

    pub(super) fn retry_view(&self, at: At, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
        if !self.failed.borrow().contains(&at) {
            return;
        }
        match at.surface.point {
            Point::Banner => {
                if !self.active(&at) || self.pending_banners.borrow().contains_key(&at) {
                    return;
                }
                self.placed(&at, island, window, cx);
            }
            Point::Line | Point::Collapsed | Point::Hover => self.placed(&at, island, window, cx),
            Point::Window | Point::Widget => {}
            Point::IslandPage if self.active(&at) && self.element(&at).is_some() => self.render_page(at, true, cx),
            _ if self.active(&at) => self.render(at, cx),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_explain_the_failure_and_only_the_host_handles_the_retry() {
        let (bridge, _) = Bridge::new(true);
        let page = At::new("one", Point::IslandPage, "page");
        let other = At::new("two", Point::IslandPage, "page");
        let tree = bridge.failed_tree(&page, Issue::Unavailable);
        fuyu_view::check(&tree).unwrap();
        let Node::Stack(card) = tree else { panic!("missing error card") };
        let Some(Node::Button(again)) = card.children.last() else { panic!("missing retry") };
        assert_eq!(again.label, "重试");
        assert!(bridge.retry_failed(&page, &again.on));
        assert!(!bridge.retry_failed(&other, &again.on));
        let banner = bridge.failed_banner(&At::new("one", Point::Banner, "notice"));
        assert!(banner.title.contains("无法显示"));
        fuyu_view::check(banner.content.as_deref().unwrap()).unwrap();
    }
}
