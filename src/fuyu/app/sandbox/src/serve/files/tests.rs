use std::collections::BTreeSet;

use super::*;

fn listed(folder: &mut Folder, room: usize) -> Vec<String> {
    let (mut names, mut cookie) = (Vec::new(), 0);
    loop {
        let mut bytes = vec![0; room];
        let used = folder.fill(cookie, &mut bytes).unwrap();
        let mut left = &bytes[..used];
        while left.len() >= 24 {
            let length = u32::from_le_bytes(left[16..20].try_into().unwrap()) as usize;
            let Some(name) = left.get(24..24 + length) else {
                break;
            };
            names.push(String::from_utf8(name.to_vec()).unwrap());
            cookie = u64::from_le_bytes(left[..8].try_into().unwrap());
            left = &left[24 + length..];
        }
        if used < room {
            return names;
        }
    }
}

#[test]
fn a_large_folder_is_read_in_pieces_and_nothing_is_missed() {
    let folder = tempfile::tempdir().unwrap();
    for number in 0..500 {
        std::fs::write(folder.path().join(format!("file-{number}")), "").unwrap();
    }
    let Ok(Handle::Dir(mut open)) = Folder::at(folder.path()) else {
        panic!("not opened")
    };
    for room in [40, 100, 4096, 1 << 20] {
        let names = listed(&mut open, room);
        assert_eq!(names.len(), 502, "{room}");
        assert_eq!(names[..2], [".", ".."]);
        assert_eq!(names.iter().collect::<BTreeSet<_>>().len(), 502);
        assert!(open.back.len() <= 1 && open.left.is_none());
    }
}

#[test]
fn a_folder_opened_to_be_read_is_a_folder_and_a_file_is_a_file() {
    let folder = tempfile::tempdir().unwrap();
    let fence = Fence::new(folder.path());
    let (inner, file) = (fence.data().join("inner"), fence.data().join("file"));
    std::fs::create_dir(&inner).unwrap();
    std::fs::write(&file, "x").unwrap();
    let ask = Opening {
        dir: 3,
        path: String::new(),
        follow: true,
        flags: 0,
        rights: RIGHT_READ,
        fd_flags: 0,
        out: 0,
    };
    let opened = open_either(&ask, &inner, &fence);
    assert!(matches!(opened, Ok(Handle::Dir(_))));
    let opened = open_either(&ask, &file, &fence);
    assert!(matches!(opened, Ok(Handle::File { .. })));
}
