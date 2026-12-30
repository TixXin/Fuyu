use app_shell_core::{tray::PageBinding, wing::WingEdge};
use app_shell_ui::{PageEntry, Standing};
use gpui::App;

use super::{Bridge, HOME, bound_install, standing};

impl Bridge {
    pub(in crate::plugins) fn tray_page_still_here(
        &self,
        edge: WingEdge,
        entry: &PageEntry,
        binding: &PageBinding,
        island_on: bool,
        reporting: bool,
        cx: &App,
    ) -> bool {
        let key = entry.key.as_str();
        let Some(tray) = self.tray_card.borrow().clone() else { return false };
        if !tray.read(cx).offers_page(key, binding, island_on) {
            return false;
        }
        {
            let layout = self.tray_layout.borrow();
            if layout.is_hidden(key) || layout.dock(key, self.wing_sides()) != edge.dock() {
                return false;
            }
        }
        if key == HOME {
            return entry.plugin.is_empty() && binding.is_home() && self.board().is_some();
        }
        let Some(kernel) = self.kernel() else { return false };
        let Some(now) = bound_install(&kernel, &kernel.plugins(), entry, binding) else { return false };
        !now.runtime_blocked && match now.status.as_ref().and_then(standing) {
            Some(Standing::Ready) => true,
            Some(Standing::Starting) => !reporting,
            _ => false,
        }
    }
}
