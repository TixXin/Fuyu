use std::path::{Path, PathBuf};

const MOST: u64 = 64 << 20;

pub const POLICY: &str = "default-src 'self' data: blob:; script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval'; \
    style-src 'self' 'unsafe-inline'; connect-src 'self' data: blob:; frame-src 'none'; object-src 'none'; \
    base-uri 'none'; form-action 'none'";

pub fn host(plugin: &str) -> String {
    let mut plain = String::new();
    for byte in plugin.bytes() {
        if byte.is_ascii_alphanumeric() && byte != b'z' {
            plain.push(byte.to_ascii_lowercase() as char);
        } else {
            plain.push_str(&format!("z{byte:02x}"));
        }
    }
    let labels: Vec<_> = plain.as_bytes().chunks(60).map(|label| String::from_utf8_lossy(label).into_owned()).collect();
    labels.join(".")
}

pub fn kind(path: &str) -> &'static str {
    let last = path.rsplit('/').next().unwrap_or(path);
    let decoded = decode_segment(last);
    let name = decoded.as_deref().unwrap_or(last);
    match name.rsplit_once('.').map(|(_, ending)| ending.to_ascii_lowercase()).as_deref() {
        Some("html") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json" | "map") => "application/json; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("avif") => "image/avif",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("ttf") => "font/ttf",
        Some("wasm") => "application/wasm",
        Some("mp3") => "audio/mpeg",
        Some("mp4") => "video/mp4",
        Some("webm") => "video/webm",
        Some("txt" | "md") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

pub fn encode_segment(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn decode_segment(part: &str) -> Option<String> {
    let bytes = part.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = part.get(index + 1..index + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn inside(root: &Path, path: &str) -> Option<PathBuf> {
    let path = path.strip_prefix('/')?;
    let mut relative = PathBuf::new();
    for part in path.split('/') {
        let decoded = decode_segment(part)?;
        if matches!(decoded.as_str(), "" | "." | "..") || decoded.contains(['/', '\\', ':', '\0']) {
            return None;
        }
        relative.push(decoded);
    }
    let root = root.canonicalize().ok()?;
    let file = root.join(relative).canonicalize().ok()?;
    (file.starts_with(&root) && file.is_file()).then_some(file)
}

pub fn read(root: &Path, path: &str) -> Option<Vec<u8>> {
    let file = inside(root, path)?;
    let size = file.metadata().ok()?.len();
    if size > MOST {
        log::warn!("plugins: a page asked for a file over 64 MB");
        return None;
    }
    std::fs::read(file).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_plugin_gets_an_address_of_its_own() {
        assert_eq!(host("@a/b-c"), "z40az2fbz2dc");
        assert_ne!(host("@a/bz"), host("@a/b"));
        assert_ne!(host("@a-b/c"), host("@a/b-c"));
        let long = host(&format!("@{}/{}", "a".repeat(60), "b".repeat(60)));
        assert!(long.split('.').all(|label| !label.is_empty() && label.len() <= 63), "{long}");
    }

    #[test]
    fn a_page_reads_only_what_is_in_its_own_folder() {
        let folder = tempfile::tempdir().unwrap();
        let page = folder.path().join("page");
        std::fs::create_dir_all(page.join("img")).unwrap();
        std::fs::write(folder.path().join("secret.txt"), "no").unwrap();
        std::fs::write(page.join("index.html"), "yes").unwrap();
        std::fs::write(page.join("img/a.svg"), "yes").unwrap();
        assert_eq!(read(&page, "/index.html").as_deref(), Some(b"yes".as_slice()));
        assert!(read(&page, "/img/a.svg").is_some());
        for bad in [
            "/../secret.txt", "/%2e%2e/secret.txt", "/img/../../secret.txt", "//index.html", "/img", "/", "index.html",
            "/C:/x", "/img\\a.svg", "/none.js", "/%2findex.html", "/%5cindex.html", "/%00", "/%ZZ", "/%FF",
        ] {
            assert!(read(&page, bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn non_ascii_web_page_and_asset_paths_are_encoded_and_decoded() {
        assert_eq!(encode_segment("页.html"), "%E9%A1%B5.html");
        assert_eq!(encode_segment("index.html"), "index.html");
        let folder = tempfile::tempdir().unwrap();
        let page = folder.path().join("page");
        std::fs::create_dir_all(page.join("图")).unwrap();
        std::fs::write(page.join("页.html"), "hi").unwrap();
        std::fs::write(page.join("图/标.svg"), "<svg/>").unwrap();
        assert_eq!(read(&page, "/%E9%A1%B5.html").as_deref(), Some(b"hi".as_slice()));
        assert_eq!(read(&page, "/%E5%9B%BE/%E6%A0%87.svg").as_deref(), Some(b"<svg/>".as_slice()));
        assert_eq!(kind("/%E9%A1%B5%2Ehtml"), "text/html; charset=utf-8");
        assert_eq!(kind("/dir.v1/plain"), "application/octet-stream");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_does_not_lead_out_of_the_folder() {
        let folder = tempfile::tempdir().unwrap();
        let page = folder.path().join("page");
        std::fs::create_dir(&page).unwrap();
        std::fs::write(folder.path().join("secret.txt"), "no").unwrap();
        std::os::unix::fs::symlink(folder.path().join("secret.txt"), page.join("a.txt")).unwrap();
        assert!(read(&page, "/a.txt").is_none());
    }
}
