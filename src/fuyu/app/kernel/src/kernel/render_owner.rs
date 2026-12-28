use fuyu_api::{BoxFuture, Failure, Frame, Surface, WidgetContext};

use crate::{
    Kernel, PluginState, lock,
    unit::{Question, RenderOwner},
};

impl Kernel {
    pub fn render_for(
        &self,
        plugin: &str,
        expected: &PluginState,
        surface: Surface,
        frame: Frame,
    ) -> BoxFuture<'static, Result<Vec<u8>, Failure>> {
        self.render_request(plugin, Some(expected), |owner| Question::Render {
            owner, surface, frame, widget: None,
        })
    }

    pub fn render_widget_for(
        &self,
        plugin: &str,
        expected: &PluginState,
        surface: Surface,
        frame: Frame,
        widget: Box<WidgetContext>,
    ) -> BoxFuture<'static, Result<Vec<u8>, Failure>> {
        self.render_request(plugin, Some(expected), |owner| Question::Render {
            owner, surface, frame, widget: Some(widget),
        })
    }

    pub fn rows_for(
        &self,
        plugin: &str,
        expected: &PluginState,
        surface: Surface,
        list: String,
        from: u32,
        to: u32,
    ) -> BoxFuture<'static, Result<Vec<u8>, Failure>> {
        self.render_request(plugin, Some(expected), |owner| Question::Rows {
            owner, surface, list, from, to,
        })
    }

    pub(super) fn render_request(
        &self,
        plugin: &str,
        expected: Option<&PluginState>,
        make: impl FnOnce(RenderOwner) -> Question,
    ) -> BoxFuture<'static, Result<Vec<u8>, Failure>> {
        let request = RenderOwner::capture(&self.0, plugin, expected)
            .map(|(id, owner)| (id, make(owner.clone()), owner));
        let kernel = self.downgrade();
        Box::pin(async move {
            let (id, question, owner) = request?;
            let kernel = kernel.upgrade().ok_or_else(RenderOwner::stale)?;
            let answer = kernel.question(&id, question).await?;
            owner.current(&lock(&kernel.0.book), &id)?;
            Ok(answer)
        })
    }
}
