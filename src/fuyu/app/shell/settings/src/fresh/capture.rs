use gpui::{
    App, AppContext, Bounds, Context, Pixels, SharedString, Size, Task, Window, WindowBounds, WindowHandle, WindowOptions, point, px,
};

use app_shell_core::open::{collapse::{CollapseMode, Trigger}, scenes::When};

use super::{FreshSettings, OpenFresh, home::Act, panels::Panel, window_options};

impl FreshSettings {
    pub fn open_hidden(
        opened: OpenFresh,
        dimensions: Size<Pixels>,
        cx: &mut App,
    ) -> Task<gpui::Result<WindowHandle<Self>>> {
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(px(0.0), px(0.0)), dimensions))),
            show: false,
            focus: false,
            ..window_options(cx)
        };
        cx.open_window(options, move |window, cx| {
            cx.new(|cx| Self::make(opened, true, window, cx))
        })
    }

    pub fn capture_results(&mut self, query: Option<SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(query) = query {
            self.panels.panel = Panel::Search;
            self.panels.query = query.clone();
            self.panels.search.update(cx, |input, cx| input.set_text(query, window, cx));
        } else {
            self.panels.panel = Panel::Changed;
        }
        self.panels.look_again(&self.known, cx);
    }

    pub fn capture_fields(&self) -> Vec<String> {
        self.panels.fields()
    }

    pub fn capture_found(&mut self, query: &str) -> Vec<String> {
        let groups = self.panels.found(query, &self.known);
        groups.iter().flat_map(|group| group.items.iter().map(|item| format!("{} › {} [{}]", group.title, item.label.lines().next().unwrap_or_default(), item.id))).collect()
    }

    pub fn capture_act(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let act = match name {
            "peek" => Act::Open(Trigger::Preview),
            "away" => Act::Close(CollapseMode::Outside),
            "edge" => Act::Tuck(When::Scenes),
            _ => Act::Close(CollapseMode::Manual),
        };
        self.act(act, true, window, cx);
    }

    pub const fn loaded(&self) -> bool {
        self.loaded
    }
}
