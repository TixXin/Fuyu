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
    [
        0x0d, 0x1a, 0x2c, 0xf0, 0x21, 0xbe, 0x50, 0x43, 0x88, 0xb0, 0x73, 0x67, 0xfc, 0x96, 0xef,
        0x3c,
    ],
    [
        0x60, 0x2c, 0x8d, 0x20, 0xea, 0x3a, 0x69, 0x10, 0xa2, 0xd7, 0x08, 0x00, 0x2b, 0x30, 0x30,
        0x9d,
    ],
];
const SOME_SHARE: &str = r"\\some\share";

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
    found.extend(
        environment_target(bytes, at, flags)
            .map(|text| PathBuf::from(expand(&text, &|name| std::env::var(name).ok()))),
    );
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
    let is_network_folder = kind == ROOT_ITEM
        && item
            .get(2..18)
            .is_some_and(|id| NETWORK_FOLDERS.iter().any(|folder| folder == id));
    if is_network_folder || kind & ITEM_FAMILY == NETWORK_ITEM {
        return Some(PathBuf::from(SOME_SHARE));
    }
    let drive = item
        .get(1..4)
        .filter(|_| kind & ITEM_FAMILY == DRIVE_ITEM)?;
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
        (
            text(28, wide).or_else(|| text(16, narrow)),
            text(32, wide).or_else(|| text(24, narrow)),
        )
    } else {
        (text(16, narrow), text(24, narrow))
    };
    base.filter(|base| !base.is_empty())
        .map(|base| PathBuf::from(base + &rest.unwrap_or_default()))
        .or_else(|| network.then(share))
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
            return Some(wide(bytes.get(at + 8 + 260..at.checked_add(size)?)?))
                .filter(|text| !text.is_empty());
        }
        at = at.checked_add(size)?;
    }
}

fn expand(text: &str, value: &dyn Fn(&str) -> Option<String>) -> String {
    let mut parts = text.split('%');
    let mut whole = parts.next().unwrap_or_default().to_owned();
    while let Some(name) = parts.next() {
        match (
            value(name).filter(|_| !name.is_empty()),
            parts.clone().next(),
        ) {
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
    bytes
        .get(at..)?
        .first_chunk()
        .map(|chunk| u16::from_le_bytes(*chunk))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    bytes
        .get(at..)?
        .first_chunk()
        .map(|chunk| u32::from_le_bytes(*chunk))
}

fn wide(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .take_while(|unit| *unit != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

fn narrow(bytes: &[u8]) -> String {
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    code_page(&bytes[..end])
}

#[cfg(windows)]
fn code_page(bytes: &[u8]) -> String {
    super::win::ansi(bytes).unwrap_or_else(|| String::from_utf8_lossy(bytes).into_owned())
}

#[cfg(not(windows))]
fn code_page(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[cfg(test)]
mod tests;
