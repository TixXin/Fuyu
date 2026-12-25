use std::path::{Path, PathBuf};

pub fn to_slash(path: &Path) -> String {
    let text = path.to_string_lossy();
    if !cfg!(windows) {
        return text.into_owned();
    }
    let text = match text.strip_prefix(r"\\?\UNC\") {
        Some(rest) => format!(r"\\{rest}"),
        None => text.strip_prefix(r"\\?\").unwrap_or(&text).to_owned(),
    };
    text.replace('\\', "/")
}

pub fn from_slash(path: &str) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(path.replace('/', r"\"))
    } else {
        let whole = path
            .strip_prefix("disk:")
            .filter(|rest| rest.starts_with('/'));
        PathBuf::from(whole.unwrap_or(path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn windows_paths_cross_the_border_with_forward_slashes() {
        assert_eq!(
            to_slash(Path::new(r"C:\Users\a b\文件.txt")),
            "C:/Users/a b/文件.txt"
        );
        assert_eq!(to_slash(Path::new(r"\\?\C:\a")), "C:/a");
        assert_eq!(
            to_slash(Path::new(r"\\?\UNC\server\share\a")),
            "//server/share/a"
        );
        assert_eq!(
            from_slash("//server/share/a"),
            PathBuf::from(r"\\server\share\a")
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn unix_paths_are_left_alone() {
        assert_eq!(to_slash(Path::new(r"/tmp/a\b")), r"/tmp/a\b");
        assert_eq!(from_slash("/tmp/a"), PathBuf::from("/tmp/a"));
        assert_eq!(from_slash("disk:/tmp/a"), PathBuf::from("/tmp/a"));
        assert_eq!(from_slash("disk:a"), PathBuf::from("disk:a"));
    }
}
