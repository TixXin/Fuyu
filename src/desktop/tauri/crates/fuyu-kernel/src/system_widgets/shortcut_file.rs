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
const SOME_SHARE: &str = r"\\share";

pub fn target(bytes: &[u8]) -> Option<PathBuf> {
    if u32_at(bytes, 0)? as usize != HEADER {
        return None;
    }
    let flags = u32_at(bytes, 0x14)?;
    let mut at = HEADER;
    if flags & HAS_ID_LIST != 0 {
        let length = u16_at(bytes, at)? as usize;
        let list = bytes.get(at + 2..at + 2 + length)?;
        if names_a_share(list) {
            return Some(PathBuf::from(SOME_SHARE));
        }
        at += 2 + length;
    }
    let mut local = None;
    if flags & HAS_LINK_INFO != 0 {
        let length = u32_at(bytes, at)? as usize;
        let info = bytes.get(at..at.checked_add(length)?)?;
        match location(info)? {
            Location::Share => return Some(PathBuf::from(SOME_SHARE)),
            Location::Local(path) => local = Some(path),
            Location::Unknown => {}
        }
        at += length;
    }
    let expanded = environment_target(bytes, at, flags).map(|text| PathBuf::from(expand(&text)));
    match expanded {
        Some(path) if path.to_string_lossy().starts_with(r"\\") => Some(path),
        other => local.map(PathBuf::from).or(other),
    }
}

enum Location {
    Share,
    Local(String),
    Unknown,
}

fn location(info: &[u8]) -> Option<Location> {
    let (header, flags) = (u32_at(info, 4)?, u32_at(info, 8)?);
    if flags & LOCAL_PATH == 0 {
        return Some(if flags & NETWORK_PATH != 0 { Location::Share } else { Location::Unknown });
    }
    let volume = u32_at(info, 12)? as usize;
    if u32_at(info, volume.checked_add(4)?) == Some(REMOTE_DRIVE) {
        return Some(Location::Share);
    }
    let path = if header >= 0x24 { wide(info.get(u32_at(info, 28)? as usize..)?) } else { narrow(info.get(u32_at(info, 16)? as usize..)?) };
    Some(Location::Local(path))
}

fn names_a_share(list: &[u8]) -> bool {
    list.windows(2).any(|pair| pair == br"\\") || list.windows(4).any(|pair| pair == b"\\\0\\\0")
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
    let Some((name, rest)) = text.strip_prefix('%').and_then(|rest| rest.split_once('%')) else { return text.to_owned() };
    std::env::var(name).map(|value| format!("{value}{rest}")).unwrap_or_else(|_| text.to_owned())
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
    String::from_utf8_lossy(&bytes[..end]).into_owned()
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

    fn info(flags: u32, drive: u32, path: &str) -> Vec<u8> {
        let mut body: Vec<u8> = [0u32, 0x1c, flags, 0x1c, 0x24, 0, 0, 8, drive].iter().flat_map(|value| value.to_le_bytes()).collect();
        body.extend(path.as_bytes());
        body.push(0);
        let length = body.len() as u32;
        body[..4].copy_from_slice(&length.to_le_bytes());
        body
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

    fn read(flags: u32, rest: &[u8]) -> Option<String> {
        target(&file(flags, rest)).map(|path| path.to_string_lossy().into_owned())
    }

    #[test]
    fn a_shortcut_says_where_it_leads_from_its_own_bytes() {
        let local = r"C:\tools\tool.exe";
        assert_eq!(read(HAS_LINK_INFO, &info(LOCAL_PATH, 3, local)).as_deref(), Some(local));
        assert_eq!(read(HAS_LINK_INFO, &info(LOCAL_PATH | NETWORK_PATH, 3, local)).as_deref(), Some(local), "a file in a folder this computer shares is still local");
        assert_eq!(read(HAS_LINK_INFO, &info(NETWORK_PATH, 0, "")).as_deref(), Some(SOME_SHARE));
        assert_eq!(read(HAS_LINK_INFO, &info(LOCAL_PATH, REMOTE_DRIVE, r"Z:\tool.exe")).as_deref(), Some(SOME_SHARE));
        let list = |name: &[u8]| [&(name.len() as u16).to_le_bytes()[..], name].concat();
        assert_eq!(read(HAS_ID_LIST, &list(br"..\\server\share")).as_deref(), Some(SOME_SHARE));
        assert_eq!(read(HAS_ID_LIST, &list(b"\x14\0C:\\tools")), None);
        let named = [&3u16.to_le_bytes()[..], b"a\0b\0c\0", &environment(r"\\server\share\tool.exe")].concat();
        assert_eq!(read(STRINGS[0] | UNICODE, &named).as_deref(), Some(r"\\server\share\tool.exe"));
    }

    #[test]
    fn a_broken_shortcut_names_nothing() {
        assert_eq!(target(b""), None);
        assert_eq!(target(b"MZ not a shortcut"), None);
        assert_eq!(read(HAS_ID_LIST, &[0xff, 0xff, 1]), None);
        assert_eq!(read(HAS_LINK_INFO, &[0xff; 40]), None);
        let whole = file(HAS_LINK_INFO, &info(LOCAL_PATH, 3, r"C:\a.exe"));
        for end in 0..whole.len() {
            let _ = target(&whole[..end]);
        }
    }

    #[cfg(windows)]
    #[test]
    fn shortcuts_made_by_windows_are_read() {
        let link = std::env::temp_dir().join(format!("fuyu-shortcut-{}.lnk", std::process::id()));
        let explorer = format!(r"{}\explorer.exe", std::env::var("WINDIR").unwrap());
        for (wanted, share) in [(explorer.as_str(), false), (r"\\localhost\fuyu-none$\tool.exe", true)] {
            let script = format!("$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}');$s.TargetPath='{wanted}';$s.Save()", link.display());
            assert!(std::process::Command::new("powershell").args(["-NoProfile", "-Command", &script]).status().unwrap().success());
            let found = target(&std::fs::read(&link).unwrap()).unwrap().to_string_lossy().to_lowercase();
            assert_eq!(found.starts_with(r"\\"), share, "{wanted}: {found}");
            assert!(share || found == wanted.to_lowercase(), "{wanted}: {found}");
        }
        std::fs::remove_file(&link).unwrap();
    }
}
