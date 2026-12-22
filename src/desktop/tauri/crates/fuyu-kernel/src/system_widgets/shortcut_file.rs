use std::path::PathBuf;

const HEADER: usize = 0x4c;
const HAS_ID_LIST: u32 = 0x1;
const HAS_LINK_INFO: u32 = 0x2;
const STRINGS: [u32; 5] = [0x4, 0x8, 0x10, 0x20, 0x40];
const UNICODE: u32 = 0x80;
const LOCAL_PATH: u32 = 0x1;
const NETWORK_PATH: u32 = 0x2;
const REMOTE_DRIVE: u32 = 4;
const ENVIRONMENT_BLOCK: u32 = 0xa000_0001;
const ITEM_FAMILY: u8 = 0x70;
const ROOT_ITEM: u8 = 0x1f;
const DRIVE_ITEM: u8 = 0x20;
const NETWORK_ITEM: u8 = 0x40;
const NETWORK_FOLDERS: [[u8; 16]; 2] = [
    [0x0d, 0x1a, 0x2c, 0xf0, 0x21, 0xbe, 0x50, 0x43, 0x88, 0xb0, 0x73, 0x67, 0xfc, 0x96, 0xef, 0x3c],
    [0x60, 0x2c, 0x8d, 0x20, 0xea, 0x3a, 0x69, 0x10, 0xa2, 0xd7, 0x08, 0x00, 0x2b, 0x30, 0x30, 0x9d],
];
const SOME_SHARE: &str = r"\\share";

pub fn targets(bytes: &[u8]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let _ = collect(bytes, &mut found);
    found
}

fn collect(bytes: &[u8], found: &mut Vec<PathBuf>) -> Option<()> {
    if u32_at(bytes, 0)? as usize != HEADER {
        return None;
    }
    let flags = u32_at(bytes, 0x14)?;
    let mut at = HEADER;
    if flags & HAS_ID_LIST != 0 {
        let length = u16_at(bytes, at)? as usize;
        found.extend(items(bytes.get(at + 2..at + 2 + length)?).filter_map(place_of));
        at += 2 + length;
    }
    if flags & HAS_LINK_INFO != 0 {
        let length = u32_at(bytes, at)? as usize;
        found.extend(location(bytes.get(at..at.checked_add(length)?)?));
        at += length;
    }
    found.extend(environment_target(bytes, at, flags).map(|text| PathBuf::from(expand(&text))));
    Some(())
}

fn items(mut list: &[u8]) -> impl Iterator<Item = &[u8]> {
    std::iter::from_fn(move || {
        let size = u16_at(list, 0)? as usize;
        let item = list.get(2..size)?;
        list = &list[size..];
        Some(item)
    })
}

fn place_of(item: &[u8]) -> Option<PathBuf> {
    let kind = *item.first()?;
    let is_network_folder = kind == ROOT_ITEM && item.get(2..18).is_some_and(|id| NETWORK_FOLDERS.iter().any(|folder| folder == id));
    if is_network_folder || kind & ITEM_FAMILY == NETWORK_ITEM {
        return Some(PathBuf::from(SOME_SHARE));
    }
    let drive = item.get(1..4).filter(|_| kind & ITEM_FAMILY == DRIVE_ITEM)?;
    (drive[0].is_ascii_alphabetic() && drive[1..] == *br":\").then(|| PathBuf::from(narrow(drive)))
}

fn location(info: &[u8]) -> Option<PathBuf> {
    let (header, flags) = (u32_at(info, 4)? as usize, u32_at(info, 8)?);
    let share = || PathBuf::from(SOME_SHARE);
    let network = flags & NETWORK_PATH != 0;
    if flags & LOCAL_PATH == 0 {
        return network.then(share);
    }
    let drive = u32_at(info, 12).and_then(|volume| u32_at(info, (volume as usize).checked_add(4)?));
    if drive == Some(REMOTE_DRIVE) {
        return Some(share());
    }
    if header < 0x1c {
        return network.then(share);
    }
    let text = |at: usize, read: fn(&[u8]) -> String| {
        let offset = u32_at(info, at)? as usize;
        (offset >= header).then(|| info.get(offset..))?.map(read)
    };
    let (base, rest) = if header >= 0x24 {
        (text(28, wide).or_else(|| text(16, narrow)), text(32, wide).or_else(|| text(24, narrow)))
    } else {
        (text(16, narrow), text(24, narrow))
    };
    base.filter(|base| !base.is_empty()).map(|base| PathBuf::from(base + &rest.unwrap_or_default())).or_else(|| network.then(share))
}

fn environment_target(bytes: &[u8], mut at: usize, flags: u32) -> Option<String> {
    let unit = if flags & UNICODE != 0 { 2 } else { 1 };
    for present in STRINGS {
        if flags & present != 0 {
            at += 2 + u16_at(bytes, at)? as usize * unit;
        }
    }
    loop {
        let size = u32_at(bytes, at)? as usize;
        if size < 4 {
            return None;
        }
        if u32_at(bytes, at + 4)? == ENVIRONMENT_BLOCK {
            return Some(wide(bytes.get(at + 8 + 260..at.checked_add(size)?)?)).filter(|text| !text.is_empty());
        }
        at = at.checked_add(size)?;
    }
}

fn expand(text: &str) -> String {
    let mut parts = text.split('%');
    let mut whole = parts.next().unwrap_or_default().to_owned();
    while let Some(name) = parts.next() {
        match (std::env::var(name).ok().filter(|_| !name.is_empty()), parts.clone().next()) {
            (Some(value), Some(after)) => {
                whole.push_str(&value);
                whole.push_str(after);
                parts.next();
            }
            _ => {
                whole.push('%');
                whole.push_str(name);
            }
        }
    }
    whole
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    bytes.get(at..)?.first_chunk().map(|chunk| u16::from_le_bytes(*chunk))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    bytes.get(at..)?.first_chunk().map(|chunk| u32::from_le_bytes(*chunk))
}

fn wide(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).take_while(|unit| *unit != 0).collect();
    String::from_utf16_lossy(&units)
}

fn narrow(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|byte| *byte == 0).unwrap_or(bytes.len());
    code_page(&bytes[..end])
}

#[cfg(windows)]
fn code_page(bytes: &[u8]) -> String {
    fuyu_platform::win32::ansi::decode(bytes).unwrap_or_else(|| String::from_utf8_lossy(bytes).into_owned())
}

#[cfg(not(windows))]
fn code_page(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[cfg(test)]
mod tests {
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
        let mut body: Vec<u8> = [0u32, 0x1c, flags, 0x1c, 0x24, 0, after, 8, drive].iter().flat_map(|value| value.to_le_bytes()).collect();
        body.extend(path.as_bytes());
        body.push(0);
        body.extend(rest.as_bytes());
        body.push(0);
        let length = body.len() as u32;
        body[..4].copy_from_slice(&length.to_le_bytes());
        body
    }

    fn id_list(items: &[&[u8]]) -> Vec<u8> {
        let mut list: Vec<u8> = items.iter().flat_map(|item| [&(item.len() as u16 + 2).to_le_bytes()[..], item].concat()).collect();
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
        targets(&file(flags, rest)).iter().map(|path| path.to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn a_shortcut_says_where_it_leads_from_its_own_bytes() {
        let local = r"C:\tools\tool.exe";
        assert_eq!(read(HAS_LINK_INFO, &info(LOCAL_PATH, 3, local, "")), [local]);
        assert_eq!(read(HAS_LINK_INFO, &info(LOCAL_PATH | NETWORK_PATH, 3, r"C:\tools\", "tool.exe")), [local], "a file in a folder this computer shares is still local");
        assert_eq!(read(HAS_LINK_INFO, &info(NETWORK_PATH, 0, "", "")), [SOME_SHARE]);
        assert_eq!(read(HAS_LINK_INFO, &info(LOCAL_PATH, REMOTE_DRIVE, r"Z:\tool.exe", "")), [SOME_SHARE]);
        for wanted in [r"\\server\share\tool.exe", r"Z:\tool.exe", "//server/share/tool.exe"] {
            let both = [info(LOCAL_PATH, 3, local, ""), 3u16.to_le_bytes().to_vec(), b"a\0b\0c\0".to_vec(), environment(wanted)].concat();
            assert_eq!(read(HAS_LINK_INFO | STRINGS[0] | UNICODE, &both), [local, wanted], "neither target hides the other");
        }
        let mut zero_suffix = info(LOCAL_PATH, 3, local, "");
        zero_suffix[24..28].copy_from_slice(&0u32.to_le_bytes());
        assert_eq!(read(HAS_LINK_INFO, &zero_suffix), [local]);
        let mut wide_zero_suffix: Vec<u8> = [0u32, 0x24, LOCAL_PATH, 0x24, 0x2c, 0, 0, 0x3e, 0, 8, 3].iter().flat_map(|value| value.to_le_bytes()).collect();
        wide_zero_suffix.extend(local.as_bytes());
        wide_zero_suffix.push(0);
        wide_zero_suffix.extend(local.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
        let wide_len = wide_zero_suffix.len() as u32;
        wide_zero_suffix[..4].copy_from_slice(&wide_len.to_le_bytes());
        assert_eq!(read(HAS_LINK_INFO, &wide_zero_suffix), [local]);
        for header in [0u32, 0x1b, 0xffff] {
            for (flags, drive, wanted) in [(NETWORK_PATH, 3, &[SOME_SHARE][..]), (LOCAL_PATH | NETWORK_PATH, 3, &[SOME_SHARE]), (LOCAL_PATH, REMOTE_DRIVE, &[SOME_SHARE]), (LOCAL_PATH, 3, &[])] {
                let mut odd_header = info(flags, drive, local, "");
                odd_header[4..8].copy_from_slice(&header.to_le_bytes());
                assert_eq!(read(HAS_LINK_INFO, &odd_header), wanted, "header {header:#x}, flags {flags}, drive {drive}");
            }
        }
        std::env::set_var("FUYU_SHORTCUT_TEST", r"\\server");
        assert_eq!(expand(r"%FUYU_SHORTCUT_TEST%\a%FUYU_SHORTCUT_TEST%b"), r"\\server\a\\serverb");
        assert_eq!(expand(r"C:\100%\%FUYU_NOT_SET%\a"), r"C:\100%\%FUYU_NOT_SET%\a");
    }

    #[test]
    fn only_items_of_a_network_place_count_whatever_bytes_the_others_hold() {
        let dated = b"\x32\0\x5c\x5c\x5c\x5c\x5c\x5c\x5c\x5c\x20\0";
        let named: Vec<u8> = [&b"\x31\0"[..], &"小作".encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>()].concat();
        assert!(named.windows(2).any(|pair| pair == br"\\"));
        assert_eq!(read(HAS_ID_LIST, &id_list(&[b"\x2fC:\\\0\0", &named, dated])), [r"C:\"]);
        assert_eq!(read(HAS_ID_LIST, &id_list(&[b"\x2fZ:\\\0\0"])), [r"Z:\"]);
        assert_eq!(read(HAS_ID_LIST, &id_list(&[b"\xc3\x01\xc5\\\\server\\share\0"])), [SOME_SHARE]);
        let network_explorer = [0x0d, 0x1a, 0x2c, 0xf0, 0x21, 0xbe, 0x50, 0x43, 0x88, 0xb0, 0x73, 0x67, 0xfc, 0x96, 0xef, 0x3c];
        let network_places = [0x60, 0x2c, 0x8d, 0x20, 0xea, 0x3a, 0x69, 0x10, 0xa2, 0xd7, 0x08, 0x00, 0x2b, 0x30, 0x30, 0x9d];
        let my_computer = [0xe0, 0x4f, 0xd0, 0x20, 0xea, 0x3a, 0x69, 0x10, 0xa2, 0xd8, 0x08, 0x00, 0x2b, 0x30, 0x30, 0x9d];
        assert_eq!(read(HAS_ID_LIST, &id_list(&[&[&[ROOT_ITEM, 0x58][..], &network_explorer].concat()])), [SOME_SHARE]);
        assert_eq!(read(HAS_ID_LIST, &id_list(&[&[&[ROOT_ITEM, 0x58][..], &network_places].concat()])), [SOME_SHARE]);
        assert!(read(HAS_ID_LIST, &id_list(&[&[&[ROOT_ITEM, 0x50][..], &my_computer].concat()])).is_empty());
    }

    #[test]
    fn a_broken_shortcut_names_nothing() {
        assert!(targets(b"").is_empty());
        assert!(targets(b"MZ not a shortcut").is_empty());
        assert!(read(HAS_ID_LIST, &[0xff, 0xff, 1]).is_empty());
        assert!(read(HAS_ID_LIST, &[4, 0, 1, 0, 0, 0]).is_empty());
        assert!(read(HAS_LINK_INFO, &[0xff; 40]).is_empty());
        let whole = file(HAS_ID_LIST | HAS_LINK_INFO, &[id_list(&[b"\x2fC:\\"]), info(LOCAL_PATH, 3, r"C:\a.exe", "")].concat());
        for end in 0..whole.len() {
            let _ = targets(&whole[..end]);
        }
    }

    #[cfg(windows)]
    #[test]
    fn shortcuts_made_by_windows_are_read() {
        let dir = std::env::temp_dir().join(format!("fuyu-shortcut-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("小作")).unwrap();
        let tool = dir.join("小作").join("tool.exe");
        std::fs::write(&tool, b"MZ").unwrap();
        let two_backslashes_twice = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_772_278_496);
        std::fs::File::options().write(true).open(&tool).unwrap().set_modified(two_backslashes_twice).unwrap();
        let link = dir.join("tool.lnk");
        let explorer = format!(r"{}\explorer.exe", std::env::var("WINDIR").unwrap());
        for (wanted, share) in [(explorer.as_str(), false), (tool.to_str().unwrap(), false), (r"\\localhost\fuyu-none$\tool.exe", true)] {
            let set = if wanted.is_ascii() {
                format!("$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}');$s.TargetPath='{wanted}'", link.display())
            } else {
                format!("$s=(New-Object -ComObject Shell.Application).NameSpace('{}').ParseName('tool.lnk').GetLink;$s.Path='{wanted}'", dir.display())
            };
            let script = format!("$ErrorActionPreference='Stop';{set};$s.Save()");
            assert!(std::process::Command::new("powershell").args(["-NoProfile", "-Command", &script]).status().unwrap().success());
            let bytes = std::fs::read(&link).unwrap();
            let found: Vec<String> = targets(&bytes).iter().map(|path| path.to_string_lossy().to_lowercase()).collect();
            assert_eq!(found.iter().any(|path| path.starts_with(r"\\")), share, "{wanted}: {found:?}");
            assert!(share || found.iter().any(|path| path.ends_with(r"\explorer.exe") || path.ends_with(r"\小作\tool.exe")), "{wanted}: {found:?}");
            assert!(!wanted.contains('作') || bytes.windows(4).any(|part| part == [0x5c; 4]), "the date in this one reads like two backslashes");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
