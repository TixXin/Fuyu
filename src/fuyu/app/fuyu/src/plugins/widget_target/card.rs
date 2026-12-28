use std::{collections::HashMap, rc::Weak, sync::Arc};

use app_kernel::{Kernel, PluginRecord, PluginState, Status};
use app_kit::{Theme, stage};
use app_render::{Event, Page};
use app_shell_native::to_front;
use app_shell_settings::widget_target::Identity;
use app_shell_ui::board::Piece;
use fuyu_api::{Edit, Frame, Point, Surface};
use fuyu_view::{Node, Rows};
use gpui::{
    App, AppContext, Bounds, Context, Entity, EntityId, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Task, TitlebarOptions, Window, WindowBounds, WindowHandle, WindowOptions, div,
    px, size,
};

use crate::plugins::{
    bridge::{At, Bridge},
    pages::is_dark,
    placed::decode,
    refresh::{Range, matching_install},
};

const SIZE: (f32, f32) = (420.0, 520.0);
const LEAST: (f32, f32) = (320.0, 240.0);
const EDGE: f32 = 16.0;

pub(in crate::plugins) struct OpenCard {
    identity: Identity,
    surface: Surface,
    pub(in crate::plugins) source: EntityId,
    window: WindowHandle<CardPage>,
}

struct Parts {
    bridge: Weak<Bridge>,
    kernel: Arc<Kernel>,
    identity: Identity,
    owner: PluginState,
    piece: Piece,
}

pub(in crate::plugins) struct CardPage {
    parts: Parts,
    surface: Surface,
    local: At,
    page: Entity<Page>,
    room: (u32, u32),
    revision: u64,
    failed: bool,
    drawing: Task<()>,
    rows: HashMap<(String, u32), Task<()>>,
}

fn room(window: &Window) -> (u32, u32) {
    let size = window.viewport_size();
    let inside = |length: f32| (length - 2.0 * EDGE).max(1.0) as u32;
    (inside(size.width.into()), inside(size.height.into()))
}

fn raise(window: WindowHandle<CardPage>, cx: &mut App) -> bool {
    cx.activate(true);
    let raised = window.update(cx, |_, window, _| {
        let raise = to_front(window);
        if raise.is_none() {
            window.activate_window();
        }
        raise
    });
    match raised {
        Ok(raise) => {
            if let Some(raise) = raise {
                cx.spawn(async move |_| raise()).detach();
            }
            true
        }
        Err(_) => false,
    }
}

impl CardPage {
    fn new(parts: Parts, surface: Surface, local: At, page: Entity<Page>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_window_bounds(window, |this, window, cx| {
            if room(window) != this.room {
                this.draw(window, cx);
            }
        })
        .detach();
        cx.on_release(Self::released).detach();
        if let Some(bridge) = parts.bridge.upgrade()
            && let Some(window) = window.window_handle().downcast::<Self>() {
            bridge.shown.borrow_mut().insert(local.clone());
            bridge.settings_views.cards.borrow_mut().push(OpenCard {
                identity: parts.identity.clone(), surface: surface.clone(), source: page.entity_id(), window,
            });
        }
        parts.kernel.visible(&parts.identity.plugin, surface.clone(), true);
        let mut made = Self {
            parts, surface, local, page,
            room: (0, 0), revision: 0, failed: false,
            drawing: Task::ready(()), rows: HashMap::new(),
        };
        made.draw(window, cx);
        made
    }

    fn released(&mut self, cx: &mut App) {
        let Some(bridge) = self.parts.bridge.upgrade() else { return };
        let source = self.page.entity_id();
        bridge.settings_views.cards.borrow_mut().retain(|card| card.source != source);
        bridge.shown.borrow_mut().remove(&self.local);
        bridge.pictures.forget(&self.local, cx);
        bridge.unbind(&self.local, cx);
        let plugin = &self.parts.identity.plugin;
        let again = bridge.settings_views.cards.borrow().iter()
            .any(|card| card.identity.plugin == *plugin && card.surface == self.surface);
        if !again {
            self.parts.kernel.visible(plugin, self.surface.clone(), false);
        }
    }

    fn owner(&self) -> Option<PluginState> {
        matching_install(&self.parts.kernel, &self.local, &self.parts.owner)
    }

    fn draw(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(bridge) = self.parts.bridge.upgrade() else { return window.remove_window() };
        let Some(owner) = self.owner() else { return window.remove_window() };
        let context = bridge.context_for(&self.parts.piece, cx);
        self.revision = context.revision;
        self.room = room(window);
        let frame = Frame::new(self.room.0, self.room.1, is_dark(cx));
        let render = self.parts.kernel.render_widget_for(
            &self.parts.identity.plugin, &owner, self.surface.clone(), frame, Box::new(context),
        );
        self.drawing = cx.spawn_in(window, async move |this, cx| {
            let tree = cx.background_spawn(async move {
                decode::<Node>(&render.await.map_err(|error| error.message)?)
            }).await;
            drop(this.update_in(cx, |this, window, cx| this.drawn(tree, window, cx)));
        });
    }

    fn drawn(&mut self, tree: Result<Node, String>, window: &mut Window, cx: &mut Context<Self>) {
        if self.owner().is_none() {
            return window.remove_window();
        }
        self.failed = tree.is_err();
        match tree {
            Ok(tree) => {
                self.rows.clear();
                self.page.update(cx, |page, cx| page.set(tree, window, cx));
                if let Some(bridge) = self.parts.bridge.upgrade() {
                    bridge.bind(&self.local, &self.page, cx);
                }
            }
            Err(_) => log::warn!("plugins: {} did not draw its card settings", self.parts.identity.plugin),
        }
        cx.notify();
    }

    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(bridge) = self.parts.bridge.upgrade() else { return window.remove_window() };
        let identity = &self.parts.identity;
        match bridge.widget_snapshot(identity.place, &identity.stored_id, cx) {
            Ok(now) if now.identity == *identity && self.owner().is_some() => {
                if now.revision != self.revision {
                    self.draw(window, cx);
                }
            }
            _ => window.remove_window(),
        }
    }

    fn rows_changed(&mut self, list: &str, cx: &mut Context<Self>) {
        self.rows.retain(|(name, _), _| name != list);
        self.page.update(cx, |page, cx| page.rows_changed(list, cx));
    }

    fn fetch(&mut self, range: Range, window: &mut Window, cx: &mut Context<Self>) {
        let Some(owner) = self.owner() else { return window.remove_window() };
        let ask = self.parts.kernel.rows_for(
            &self.parts.identity.plugin, &owner, self.surface.clone(), range.list.clone(), range.from, range.to,
        );
        let key = (range.list.clone(), range.from);
        let task = cx.spawn_in(window, async move |this, cx| {
            let rows = cx.background_spawn(async move {
                decode::<Rows>(&ask.await.map_err(|error| error.message)?)
            }).await;
            drop(this.update_in(cx, |this, window, cx| {
                let rows = rows.ok().filter(|rows| range.accepts(this.page.entity_id(), range.version, rows));
                let ok = rows.is_some_and(|rows| {
                    this.page.update(cx, |page, cx| page.put_rows(&range.list, rows.from, rows.rows, window, cx))
                });
                if !ok {
                    this.page.update(cx, |page, cx| page.rows_failed(&range.list, range.from, cx));
                } else if let Some(bridge) = this.parts.bridge.upgrade() {
                    bridge.bind(&this.local, &this.page, cx);
                }
            }));
        });
        self.rows.insert(key, task);
    }

    fn told(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        if self.owner().is_none() {
            return window.remove_window();
        }
        let (kernel, plugin, surface) = (&self.parts.kernel, &self.parts.identity.plugin, self.surface.clone());
        match event {
            Event::Rows { list, from, to } => {
                let source = self.page.entity_id();
                self.fetch(Range { source, version: 0, list, from, to }, window, cx);
            }
            Event::Act(act) => kernel.act(plugin, surface, act),
            Event::Press { act, seal } => kernel.press(plugin, surface, act, seal),
            Event::Drive { channel, value, final_value } => {
                if let Some(bridge) = self.parts.bridge.upgrade() {
                    bridge.drive(&self.local, channel, value, final_value, cx);
                }
            }
            Event::Link(url) if ["https://", "http://", "mailto:"].iter().any(|start| url.starts_with(start)) => cx.open_url(&url),
            Event::Link(_) => log::warn!("plugins: {plugin} linked to an address that is not opened"),
        }
    }
}

impl Render for CardPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let said = self.failed.then(|| {
            let chinese = self.parts.bridge.upgrade().is_some_and(|bridge| bridge.chinese.get());
            div().text_color(theme.colors.warn)
                .child(if chinese { "插件没有画出这张卡的设置" } else { "The plugin did not draw the settings of this card" })
        });
        let body = div()
            .id("card-settings")
            .size_full()
            .overflow_y_scroll()
            .p(px(EDGE))
            .bg(theme.colors.base)
            .children(said)
            .child(self.page.clone())
            .children(self.page.read(cx).toasts());
        stage(theme, body)
    }
}

impl Bridge {
    pub(super) fn open_card_page(&self, identity: &Identity, cx: &mut App) -> bool {
        let open = self.settings_views.cards.borrow().iter()
            .find(|card| card.identity == *identity).map(|card| card.window);
        if let Some(window) = open {
            drop(window.update(cx, |card, window, cx| card.sync(window, cx)));
            if raise(window, cx) {
                return true;
            }
        }
        let Some(kernel) = self.kernel() else { return false };
        let Some(plugin) = kernel.plugins().into_iter().find(|plugin| plugin.id.as_ref() == identity.plugin) else { return false };
        let Some(title) = plugin.manifest.as_ref().and_then(|manifest| {
            manifest.points.iter().find(|point| point.kind == Point::Widget && point.id == identity.widget)
                .map(|point| point.title.get(self.locale()).to_owned())
        }) else { return false };
        let Some(PluginRecord::Installed(owner)) = kernel.plugin_states().remove(&identity.plugin) else { return false };
        let Some(piece) = self.faces.borrow().showing()
            .find(|piece| piece.id == identity.sdk_instance && piece.plugin == identity.plugin && piece.widget == identity.widget)
            .cloned() else { return false };
        let word = if self.chinese.get() { "组件设置" } else { "Widget settings" };
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(SIZE.0), px(SIZE.1)), cx))),
            titlebar: Some(TitlebarOptions { title: Some(format!("{title} · {word}").into()), ..TitlebarOptions::default() }),
            window_min_size: Some(size(px(LEAST.0), px(LEAST.1))),
            ..WindowOptions::default()
        };
        let surface = Surface::new(Point::Settings, identity.widget.clone())
            .with_instance(Some(identity.sdk_instance.clone()));
        let mut local = At::new(&identity.plugin, Point::Settings, &identity.widget);
        local.surface.instance = Some(format!("card:{}", identity.sdk_instance));
        let page = self.page_for(&kernel, &local, None, cx);
        let parts = Parts { bridge: self.me.clone(), kernel, identity: identity.clone(), owner, piece };
        let opening = cx.open_window(options, move |window, cx| {
            cx.new(|cx| CardPage::new(parts, surface, local, page, window, cx))
        });
        let plugin = identity.plugin.clone();
        cx.spawn(async move |cx| match opening.await {
            Ok(window) => {
                cx.update(|cx| raise(window, cx));
            }
            Err(error) => log::warn!("plugins: the card settings window of {plugin} did not open: {error:#}"),
        })
        .detach();
        true
    }

    fn each_card(
        &self, wanted: impl Fn(&OpenCard) -> bool,
        act: impl Fn(&mut CardPage, &mut Window, &mut Context<CardPage>), cx: &mut App,
    ) {
        let windows: Vec<_> = self.settings_views.cards.borrow().iter()
            .filter(|card| wanted(card)).map(|card| card.window).collect();
        for window in windows {
            drop(window.update(cx, |card, window, cx| act(card, window, cx)));
        }
    }

    pub(in crate::plugins) fn check_card_pages(&self, cx: &mut App) {
        if self.settings_views.cards.borrow().is_empty() {
            return;
        }
        let bridge = self.me.clone();
        cx.defer(move |cx| {
            if let Some(bridge) = bridge.upgrade() {
                bridge.each_card(|_| true, CardPage::sync, cx);
            }
        });
    }

    pub(in crate::plugins) fn redraw_card_pages(&self, cx: &mut App) {
        self.each_card(|_| true, CardPage::draw, cx);
    }

    pub(in crate::plugins) fn card_status(&self, plugin: &str, status: &Status, cx: &mut App) {
        let running = matches!(status, Status::Running);
        self.each_card(
            |card| card.identity.plugin == plugin,
            |card, window, cx| if running { card.draw(window, cx) } else { card.sync(window, cx) },
            cx,
        );
    }

    pub(in crate::plugins) fn card_changed(&self, plugin: &str, surface: &Surface, list: Option<&str>, cx: &mut App) {
        self.each_card(
            |card| card.identity.plugin == plugin && card.surface == *surface,
            |card, window, cx| match list {
                Some(list) => card.rows_changed(list, cx),
                None => card.draw(window, cx),
            },
            cx,
        );
    }

    pub(in crate::plugins) fn card_edit(&self, plugin: &str, surface: &Surface, key: &str, edit: Edit, cx: &mut App) {
        self.each_card(
            |card| card.identity.plugin == plugin && card.surface == *surface,
            |card, window, cx| {
                card.page.update(cx, |page, cx| page.edit(key, edit.clone(), window, cx));
            },
            cx,
        );
    }

    pub(in crate::plugins) fn card_told(&self, source: EntityId, event: Event, cx: &mut App) {
        let open = self.settings_views.cards.borrow().iter()
            .find(|card| card.source == source).map(|card| card.window);
        if let Some(window) = open {
            drop(window.update(cx, |card, window, cx| card.told(event, window, cx)));
        }
    }
}
