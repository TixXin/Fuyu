const HTML_HEAD: &str = "<html>\r\n<body>\r\n<!--StartFragment-->";
const HTML_TAIL: &str = "<!--EndFragment-->\r\n</body>\r\n</html>";
const DROP_HEADER: usize = 20;

pub fn wide_text(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

pub fn text_of_wide(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .take_while(|unit| *unit != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

pub fn text_of_utf8(bytes: &[u8]) -> String {
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

pub fn cf_html(fragment: &str) -> Vec<u8> {
    let header = |start_html: usize, end_html: usize, start: usize, end: usize| {
        format!(
            "Version:0.9\r\nStartHTML:{start_html:010}\r\nEndHTML:{end_html:010}\r\nStartFragment:{start:010}\r\nEndFragment:{end:010}\r\n"
        )
    };
    let start_html = header(0, 0, 0, 0).len();
    let start = start_html + HTML_HEAD.len();
    let end = start + fragment.len();
    let end_html = end + HTML_TAIL.len();
    let mut bytes = header(start_html, end_html, start, end).into_bytes();
    for part in [HTML_HEAD, fragment, HTML_TAIL, "\0"] {
        bytes.extend_from_slice(part.as_bytes());
    }
    bytes
}

pub fn html_fragment(bytes: &[u8]) -> Option<String> {
    let head = text_of_utf8(&bytes[..bytes.len().min(1024)]);
    let offset = |key: &str| -> Option<usize> {
        let line = head.lines().find_map(|line| line.strip_prefix(key))?;
        line.trim().parse().ok()
    };
    let between = |start: &str, end: &str| bytes.get(offset(start)?..offset(end)?);
    let part =
        between("StartFragment:", "EndFragment:").or_else(|| between("StartHTML:", "EndHTML:"))?;
    Some(String::from_utf8_lossy(part).into_owned())
}

pub fn drop_files(paths: &[String]) -> Vec<u8> {
    let mut bytes = vec![0; DROP_HEADER];
    bytes[0] = DROP_HEADER as u8;
    bytes[16] = 1;
    for path in paths {
        bytes.extend(wide_text(&path.replace('/', r"\")));
    }
    bytes.extend([0, 0]);
    bytes
}

pub fn dropped_files(bytes: &[u8]) -> Vec<String> {
    let Some(header) = bytes.first_chunk::<DROP_HEADER>() else {
        return Vec::new();
    };
    let start = u32::from_le_bytes([header[0], header[1], header[2], header[3]]) as usize;
    let is_wide = header[16..20] != [0; 4];
    let Some(list) = bytes.get(start..) else {
        return Vec::new();
    };
    let names: Vec<String> = if is_wide {
        let units: Vec<u16> = list
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        units
            .split(|unit| *unit == 0)
            .take_while(|name| !name.is_empty())
            .map(String::from_utf16_lossy)
            .collect()
    } else {
        list.split(|byte| *byte == 0)
            .take_while(|name| !name.is_empty())
            .map(|name| String::from_utf8_lossy(name).into_owned())
            .collect()
    };
    names
        .into_iter()
        .map(|name| name.replace('\\', "/"))
        .collect()
}

pub fn is_unc(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("//") else {
        return false;
    };
    match rest.strip_prefix("?/").or_else(|| rest.strip_prefix("./")) {
        Some(device) => device
            .get(..4)
            .is_some_and(|head| head.eq_ignore_ascii_case("UNC/")),
        None => true,
    }
}

pub fn file_url(path: &str) -> String {
    let mut url = String::from("file://");
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~".contains(&byte) {
            url.push(char::from(byte));
        } else {
            url.push_str(&format!("%{byte:02X}"));
        }
    }
    url
}

pub fn path_of_file_url(bytes: &[u8]) -> Option<String> {
    let url = text_of_utf8(bytes);
    let rest = url.strip_prefix("file://")?;
    let path = &rest[rest.find('/')?..];
    let mut decoded = Vec::with_capacity(path.len());
    let mut left = path.as_bytes();
    while let Some((&byte, after)) = left.split_first() {
        let escaped = after
            .first_chunk::<2>()
            .filter(|_| byte == b'%')
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        match escaped {
            Some(value) => {
                decoded.push(value);
                left = &after[2..];
            }
            None => {
                decoded.push(byte);
                left = after;
            }
        }
    }
    let path = String::from_utf8(decoded).ok()?;
    Some(path.strip_suffix('/').unwrap_or(&path).to_owned()).filter(|path| !path.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_comes_back_as_the_fragment_that_went_in() {
        let fragment = "<b>浮屿</b>";
        assert_eq!(html_fragment(&cf_html(fragment)).as_deref(), Some(fragment));
        assert_eq!(html_fragment(b"no header at all"), None);
        let past_the_end = b"StartFragment:0000000010\r\nEndFragment:0000009999\r\n";
        assert_eq!(html_fragment(past_the_end), None);
    }

    #[test]
    fn a_file_list_goes_both_ways_and_nonsense_gives_nothing() {
        let paths = vec!["C:/a b/文件.txt".to_owned(), "D:/x".to_owned()];
        assert_eq!(dropped_files(&drop_files(&paths)), paths);
        assert!(dropped_files(&[1, 2, 3]).is_empty());
        let mut broken = drop_files(&paths);
        broken[1] = 0xff;
        assert!(dropped_files(&broken).is_empty());
    }

    #[test]
    fn text_stops_at_the_first_zero() {
        let mut bytes = wide_text("a中");
        bytes.extend(wide_text("left over"));
        assert_eq!(text_of_wide(&bytes), "a中");
        assert_eq!(text_of_utf8(b"ab\0cd"), "ab");
        assert_eq!(text_of_wide(&[1]), "");
    }

    #[test]
    fn a_share_is_told_apart_from_a_local_path() {
        for path in [
            "//server/share/a.txt",
            "//?/UNC/server/share",
            "//./unc/server/a",
        ] {
            assert!(is_unc(path), "{path}");
        }
        for path in ["C:/a.txt", "/Users/a", "//?/C:/a.txt", "//./pipe/x", "a//b"] {
            assert!(!is_unc(path), "{path}");
        }
    }

    #[test]
    fn a_file_url_keeps_spaces_and_other_letters() {
        let path = "/Users/a b/文%件.txt";
        assert_eq!(
            path_of_file_url(file_url(path).as_bytes()).as_deref(),
            Some(path)
        );
        assert_eq!(
            path_of_file_url(b"file://localhost/tmp/x/").as_deref(),
            Some("/tmp/x")
        );
        assert_eq!(path_of_file_url(b"https://a/b"), None);
    }
}
