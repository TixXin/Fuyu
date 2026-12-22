use windows::Win32::Globalization::{MultiByteToWideChar, CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS};

pub fn decode(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() {
        return Some(String::new());
    }
    let flags = MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0);
    let needed = unsafe { MultiByteToWideChar(CP_ACP, flags, bytes, None) };
    let mut wide = vec![0u16; usize::try_from(needed).ok().filter(|&length| length > 0)?];
    let written = unsafe { MultiByteToWideChar(CP_ACP, flags, bytes, Some(&mut wide)) };
    let written = usize::try_from(written).ok().filter(|&length| length > 0)?;
    Some(String::from_utf16_lossy(&wide[..written.min(wide.len())]))
}

#[cfg(test)]
mod tests {
    use super::decode;

    #[test]
    fn plain_text_reads_the_same_in_every_code_page() {
        assert_eq!(decode(br"C:\tools\tool.exe").as_deref(), Some(r"C:\tools\tool.exe"));
        assert_eq!(decode(b"").as_deref(), Some(""));
    }
}
