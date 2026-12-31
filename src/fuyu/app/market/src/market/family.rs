use app_kernel::Patience;

use super::{Market, putting::Agreed};

impl Market {
    /// Installs the parts a plugin brings along that were never here. What fails stays in the
    /// market with its reason and does not hold up the rest.
    pub async fn put_parts(&self, id: &str) {
        let Some(plugin) = self.installed(id) else { return };
        let Some(manifest) = plugin.manifest.as_deref() else { return };
        for part in manifest.parts() {
            if self.brings(id, part) {
                let _ = self.put(part, Patience::User, Agreed::Pressed).await;
            }
        }
    }

    fn brings(&self, head: &str, part: &str) -> bool {
        if self.installed(part).is_some() || self.was_installed(part) {
            return false;
        }
        let Ok((index, _)) = self.index() else { return false };
        let (Some(head), Some(part)) = (index.get(head), index.get(part)) else { return false };
        head.official == part.official && head.publisher == part.publisher
            && part.releases.iter().any(|release| release.part_of.as_deref() == Some(head.id.as_str()))
    }
}
