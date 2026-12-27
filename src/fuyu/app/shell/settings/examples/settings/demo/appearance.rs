use std::sync::OnceLock;

use app_kernel::Preferences;
use app_shell_settings::Desk;
use tempfile::TempDir;

#[derive(Default)]
pub(super) struct Sample(OnceLock<(Desk, TempDir)>);

impl Sample {
    pub(super) fn desk(&self) -> &Desk {
        &self.0.get_or_init(|| {
            let folder = tempfile::tempdir().expect("创建外观示例目录");
            let kept = Preferences::open(folder.path().join("appearance.json")).0;
            (Desk::new(kept), folder)
        }).0
    }
}
