use std::{os::unix::fs::MetadataExt, path::Path};

unsafe extern "C" {
    fn geteuid() -> u32;
}

pub fn others_can_write(path: &Path) -> Option<bool> {
    let found = std::fs::metadata(path).ok()?;
    let me = unsafe { geteuid() };
    Some(grants_others(found.mode(), found.uid(), me))
}

fn grants_others(mode: u32, uid: u32, me: u32) -> bool {
    mode & 0o022 != 0 || (uid != 0 && uid != me)
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_system_base::test_dir::TestDir;
    use std::{fs, os::unix::fs::PermissionsExt};

    #[test]
    fn mode_and_owner_determine_whether_others_can_write() {
        assert!(!grants_others(0o100600, 501, 501));
        assert!(!grants_others(0o100644, 501, 501));
        assert!(grants_others(0o100664, 501, 501));
        assert!(grants_others(0o100602, 501, 501));
        assert!(!grants_others(0o100644, 0, 501));
        assert!(grants_others(0o100664, 0, 501));
        assert!(grants_others(0o100600, 502, 501));
    }

    #[test]
    fn file_permissions_are_read_from_disk() {
        let dir = TestDir::new("fs-mac-access");
        let file = dir.join("note");
        fs::write(&file, b"x").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(others_can_write(&file), Some(false));
        fs::set_permissions(&file, fs::Permissions::from_mode(0o664)).unwrap();
        assert_eq!(others_can_write(&file), Some(true));
        assert_eq!(others_can_write(&dir.join("missing")), None);
    }
}
