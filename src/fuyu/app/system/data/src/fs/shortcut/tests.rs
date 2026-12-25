use super::*;

fn file(flags: u32, rest: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0; HEADER];
    bytes[0] = HEADER as u8;
    bytes[0x14..0x18].copy_from_slice(&flags.to_le_bytes());
    bytes.extend(rest);
    bytes
}

fn info(flags: u32, drive: u32, path: &str, rest: &str) -> Vec<u8> {
    let after = 0x24 + path.len() as u32 + 1;
    let mut body: Vec<u8> = [0u32, 0x1c, flags, 0x1c, 0x24, 0, after, 8, drive]
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect();
    body.extend(path.as_bytes());
    body.push(0);
    body.extend(rest.as_bytes());
    body.push(0);
    let length = body.len() as u32;
    body[..4].copy_from_slice(&length.to_le_bytes());
    body
}

fn id_list(items: &[&[u8]]) -> Vec<u8> {
    let mut list: Vec<u8> = items
        .iter()
        .flat_map(|item| [&(item.len() as u16 + 2).to_le_bytes()[..], item].concat())
        .collect();
    list.extend([0, 0]);
    [&(list.len() as u16).to_le_bytes()[..], &list].concat()
}

fn environment(path: &str) -> Vec<u8> {
    let mut block = vec![0u8; 0x314];
    block[..4].copy_from_slice(&0x314u32.to_le_bytes());
    block[4..8].copy_from_slice(&ENVIRONMENT_BLOCK.to_le_bytes());
    for (at, unit) in path.encode_utf16().enumerate() {
        block[268 + at * 2..270 + at * 2].copy_from_slice(&unit.to_le_bytes());
    }
    block
}

fn read(flags: u32, rest: &[u8]) -> Vec<String> {
    targets(&file(flags, rest))
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn a_shortcut_says_where_it_leads_from_its_own_bytes() {
    let local = r"C:\tools\tool.exe";
    assert_eq!(
        read(HAS_LINK_INFO, &info(LOCAL_PATH, 3, local, "")),
        [local]
    );
    assert_eq!(
        read(
            HAS_LINK_INFO,
            &info(LOCAL_PATH | NETWORK_PATH, 3, r"C:\tools\", "tool.exe")
        ),
        [local],
        "a file in a folder this computer shares is still local"
    );
    assert_eq!(
        read(HAS_LINK_INFO, &info(NETWORK_PATH, 0, "", "")),
        [SOME_SHARE]
    );
    assert_eq!(
        read(
            HAS_LINK_INFO,
            &info(LOCAL_PATH, REMOTE_DRIVE, r"Z:\tool.exe", "")
        ),
        [SOME_SHARE]
    );
    for wanted in [
        r"\\server\share\tool.exe",
        r"Z:\tool.exe",
        "//server/share/tool.exe",
    ] {
        let both = [
            info(LOCAL_PATH, 3, local, ""),
            3u16.to_le_bytes().to_vec(),
            b"a\0b\0c\0".to_vec(),
            environment(wanted),
        ]
        .concat();
        assert_eq!(
            read(HAS_LINK_INFO | STRINGS[0] | UNICODE, &both),
            [local, wanted],
            "neither target hides the other"
        );
    }
    let mut zero_suffix = info(LOCAL_PATH, 3, local, "");
    zero_suffix[24..28].copy_from_slice(&0u32.to_le_bytes());
    assert_eq!(read(HAS_LINK_INFO, &zero_suffix), [local]);
    let mut wide_zero_suffix: Vec<u8> = [0u32, 0x24, LOCAL_PATH, 0x24, 0x2c, 0, 0, 0x3e, 0, 8, 3]
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect();
    wide_zero_suffix.extend(local.as_bytes());
    wide_zero_suffix.push(0);
    wide_zero_suffix.extend(local.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
    let wide_len = wide_zero_suffix.len() as u32;
    wide_zero_suffix[..4].copy_from_slice(&wide_len.to_le_bytes());
    assert_eq!(read(HAS_LINK_INFO, &wide_zero_suffix), [local]);
    for header in [0u32, 0x1b, 0xffff] {
        for (flags, drive, wanted) in [
            (NETWORK_PATH, 3, &[SOME_SHARE][..]),
            (LOCAL_PATH | NETWORK_PATH, 3, &[SOME_SHARE]),
            (LOCAL_PATH, REMOTE_DRIVE, &[SOME_SHARE]),
            (LOCAL_PATH, 3, &[]),
        ] {
            let mut odd_header = info(flags, drive, local, "");
            odd_header[4..8].copy_from_slice(&header.to_le_bytes());
            assert_eq!(
                read(HAS_LINK_INFO, &odd_header),
                wanted,
                "header {header:#x}, flags {flags}, drive {drive}"
            );
        }
    }
    let known = |name: &str| (name == "SHARE").then(|| r"\\server".to_owned());
    assert_eq!(expand(r"%SHARE%\a%SHARE%b", &known), r"\\server\a\\serverb");
    assert_eq!(expand(r"C:\100%\%OTHER%\a", &known), r"C:\100%\%OTHER%\a");
}

#[test]
fn only_items_of_a_network_place_count_whatever_bytes_the_others_hold() {
    let dated = b"\x32\0\x5c\x5c\x5c\x5c\x5c\x5c\x5c\x5c\x20\0";
    let named: Vec<u8> = [
        &b"\x31\0"[..],
        &"小作"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<u8>>(),
    ]
    .concat();
    assert!(named.windows(2).any(|pair| pair == br"\\"));
    assert_eq!(
        read(HAS_ID_LIST, &id_list(&[b"\x2fC:\\\0\0", &named, dated])),
        [r"C:\"]
    );
    assert_eq!(read(HAS_ID_LIST, &id_list(&[b"\x2fZ:\\\0\0"])), [r"Z:\"]);
    assert_eq!(
        read(HAS_ID_LIST, &id_list(&[b"\xc3\x01\xc5\\\\server\\share\0"])),
        [SOME_SHARE]
    );
    let network_explorer = [
        0x0d, 0x1a, 0x2c, 0xf0, 0x21, 0xbe, 0x50, 0x43, 0x88, 0xb0, 0x73, 0x67, 0xfc, 0x96, 0xef,
        0x3c,
    ];
    let network_places = [
        0x60, 0x2c, 0x8d, 0x20, 0xea, 0x3a, 0x69, 0x10, 0xa2, 0xd7, 0x08, 0x00, 0x2b, 0x30, 0x30,
        0x9d,
    ];
    let my_computer = [
        0xe0, 0x4f, 0xd0, 0x20, 0xea, 0x3a, 0x69, 0x10, 0xa2, 0xd8, 0x08, 0x00, 0x2b, 0x30, 0x30,
        0x9d,
    ];
    assert_eq!(
        read(
            HAS_ID_LIST,
            &id_list(&[&[&[ROOT_ITEM, 0x58][..], &network_explorer].concat()])
        ),
        [SOME_SHARE]
    );
    assert_eq!(
        read(
            HAS_ID_LIST,
            &id_list(&[&[&[ROOT_ITEM, 0x58][..], &network_places].concat()])
        ),
        [SOME_SHARE]
    );
    assert!(
        read(
            HAS_ID_LIST,
            &id_list(&[&[&[ROOT_ITEM, 0x50][..], &my_computer].concat()])
        )
        .is_empty()
    );
}

#[test]
fn a_broken_shortcut_names_nothing() {
    assert!(targets(b"").is_empty());
    assert!(targets(b"MZ not a shortcut").is_empty());
    assert!(read(HAS_ID_LIST, &[0xff, 0xff, 1]).is_empty());
    assert!(read(HAS_ID_LIST, &[4, 0, 1, 0, 0, 0]).is_empty());
    assert!(read(HAS_LINK_INFO, &[0xff; 40]).is_empty());
    let whole = file(
        HAS_ID_LIST | HAS_LINK_INFO,
        &[
            id_list(&[b"\x2fC:\\"]),
            info(LOCAL_PATH, 3, r"C:\a.exe", ""),
        ]
        .concat(),
    );
    for end in 0..whole.len() {
        let _ = targets(&whole[..end]);
    }
}
