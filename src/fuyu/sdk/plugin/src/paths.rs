/// 把系统给的完整路径写成插件里打得开的样子。
///
/// Windows 的 `C:\a\b` 写成 `C:/a/b`，macOS 的 `/Users/a` 写成 `disk:/Users/a`。
/// 相对路径和已经换过的原样返回。系统能力（`fs/v1` 等）两种写法都认，只有标准库要用这个。
pub fn file_path(path: &str) -> String {
    if path.starts_with('/') {
        format!("disk:{path}")
    } else if path.as_bytes().get(1) == Some(&b':') {
        path.replace('\\', "/")
    } else {
        path.to_owned()
    }
}
