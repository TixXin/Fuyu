use fuyu_api::{Failure, service};
use serde::{Deserialize, Serialize};

mod fake;

pub use fake::FakeDialog;

/// 系统路径选择框。
pub const SERVICE: &str = "dialog/v1";

/// 一次最多选多少个文件。超过时整次失败。
pub const MAX_FILES: usize = 256;

/// 所有返回路径的 UTF-8 字节数上限，给 JSON 转义和消息头留出空间。
pub const MAX_PATH_BYTES: usize = 512 * 1024;

/// 选文件。默认只选一个。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct OpenFiles {
    /// 允许一次选多个文件。
    #[serde(default)]
    pub multiple: bool,
}

impl OpenFiles {
    /// 单选。
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(OpenFiles { with_multiple => multiple: bool });

/// 只选保存位置，不创建或改写文件。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SaveFile {
    /// 建议的文件名，含扩展名，不带目录。用户可以改。
    pub name: String,
}

impl SaveFile {
    /// 把文件名原样交给系统。
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }

    /// 只接受单个文件名。两种系统都拒绝盘符、目录和控制字符。
    pub fn validate(&self) -> Result<(), Failure> {
        let name = self.name.as_str();
        if matches!(name.trim(), "" | "." | "..")
            || name.contains(['/', '\\', ':']) || name.chars().any(char::is_control)
        {
            return Err(Failure::new(Failure::BAD_PARAMS, "expected a file name without a directory"));
        }
        Ok(())
    }
}

service! {
    /// 在用户动作里调用。成功返回绝对路径，用户取消返回空值。已有选择框时返回 busy。
    pub trait Dialog as DialogV1 = "dialog/v1" {
        /// 按系统给的顺序返回全部文件。单选也返回列表。
        async fn open_files(OpenFiles) -> Option<Vec<String>>, within 300;
        /// 选一个目录。
        async fn open_folder(()) -> Option<String>, within 300;
        /// 让用户指定一个保存位置。只返回路径。
        async fn save_file(SaveFile) -> Option<String>, within 300;
    }
}

/// 检查一次确认的整批路径。取消时不传空列表，直接返回空值。
pub fn check_selection(paths: &[String], multiple: bool) -> Result<(), Failure> {
    if paths.len() > MAX_FILES || paths.iter().map(String::len).sum::<usize>() > MAX_PATH_BYTES {
        return Err(Failure::new(Failure::TOO_LARGE, "selection exceeds the dialog limit"));
    }
    if paths.is_empty() || (!multiple && paths.len() != 1)
        || paths.iter().any(|path| !absolute(path) || path.contains('\0'))
    {
        return Err(Failure::new(Failure::BAD_RESULT, "invalid selection"));
    }
    Ok(())
}

fn absolute(path: &str) -> bool {
    if path.starts_with('/') {
        return true;
    }
    matches!(path.as_bytes(), [drive, b':', b'/', ..] if drive.is_ascii_alphabetic())
        && !path.contains('\\')
}

#[cfg(test)]
mod tests;
