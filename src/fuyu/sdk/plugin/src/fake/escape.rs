use fuyu_api::{Surface, UserAct};

use super::Fake;
use crate::Plugin;

impl<P: Plugin> Fake<P> {
    /// 在这一页（或小窗）上按一下 Esc，和主程序里的顺序一样：有按钮正在问“确定吗”就不问了；
    /// 没有就做 [`on_escape`](crate::view::Stack::on_escape) 写的动作。
    ///
    /// 返回 `false` 是谁都没收，岛会收起来，小窗会关掉。
    pub fn escape_page(&mut self, surface: &Surface) -> bool {
        if !self.asking(surface).is_empty() {
            self.asking.retain(|(press, _)| press.surface != *surface);
            return true;
        }
        let Some(action) = self.render(surface).escape().cloned() else { return false };
        self.act(surface, UserAct { action, ..UserAct::default() });
        true
    }
}
