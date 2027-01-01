use super::{Arc, Board, Closed, Package, Point, Shared, Stored, Surface, Weak};
use crate::unit::BannerRecipient;

impl Board {
    pub(crate) fn connect_banners(&self, shared: &Arc<Shared>) {
        self.1.get_or_init(|| Arc::downgrade(shared));
    }

    pub(super) fn banner_recipient(
        &self, plugin: &str, surface: &Surface, owner: &Weak<Package>,
    ) -> Option<BannerRecipient> {
        if surface.point != Point::Banner {
            return None;
        }
        let shared = self.1.get()?.upgrade()?;
        BannerRecipient::capture(&shared, plugin, owner)
    }
}

impl Stored {
    pub(super) fn notify_close(self, shared: &Shared, plugin: &str, id: &str, why: Closed) {
        let Some(recipient) = self.recipient else { return };
        let unavailable = self.delivery.is_none().then_some(self.revision);
        recipient.notify(shared, plugin, self.answer_owner, Surface::new(Point::Banner, id), unavailable, why);
    }
}
