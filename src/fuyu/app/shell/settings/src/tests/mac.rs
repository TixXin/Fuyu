use std::path::PathBuf;

use app_kernel::Preferences;

use super::source::{Said, Told};
use crate::{Desk, MacSettings, Source};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "fuyu-settings-{name}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("temp folder");
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn mac_settings_round_trip_through_the_desk_and_test_source() {
    let folder = Folder::new("mac-round-trip");
    let (kept, _) = Preferences::open(folder.0.join("settings.json"));
    let desk = Desk::new(kept);
    let usual = MacSettings::default();
    assert_eq!(desk.mac(), (usual, None));
    desk.set_mac(&usual).expect("saved");
    assert_eq!(desk.mac(), (usual, None));

    let told = Told::default();
    told.set_mac(&usual).expect("recorded");
    assert_eq!(told.take(), [Said::Mac(usual)]);
    assert_eq!(told.mac(), (usual, None));
}
