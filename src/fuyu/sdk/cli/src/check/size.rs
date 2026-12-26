use std::path::Path;

use super::Report;

const WHOLE_LIMIT: u64 = 100 << 20;
const FILES_LIMIT: usize = 5000;

pub(super) fn check(dir: &Path, packed: bool, report: &mut Report) {
    let mut bytes = if packed { 0 } else { report.wasm_bytes.unwrap_or_default() };
    let mut count = 0;
    let mut folders = vec![dir.to_owned()];
    while let Some(folder) = folders.pop() {
        let entries = match std::fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(error) => {
                report.error(&folder, 1, error.to_string(), "检查目录是否可读 / make the directory readable");
                continue;
            }
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    report.error(&folder, 1, error.to_string(), "检查目录是否可读 / make the directory readable");
                    continue;
                }
            };
            if !packed && folder == dir && !matches!(entry.file_name().to_str(), Some("assets" | "README.md" | "CHANGELOG.md" | "LICENSE")) {
                continue;
            }
            let path = entry.path();
            count += 1;
            if count > FILES_LIMIT {
                report.error(dir, 1, "包内项目超过 5000 个 / more than 5000 entries", "移除多余资源 / remove unused assets");
                return;
            }
            match std::fs::symlink_metadata(&path) {
                Ok(meta) if meta.is_dir() => folders.push(path.clone()),
                Ok(meta) if meta.is_file() => bytes = bytes.saturating_add(meta.len()),
                Ok(_) => report.error(&path, 1, "包内不能放链接或特殊文件 / unsupported file", "换成普通文件 / use a regular file"),
                Err(error) => report.error(&path, 1, error.to_string(), "检查文件是否可读 / make the file readable"),
            }
            if bytes > WHOLE_LIMIT {
                report.error(&path, 1, format!("包内文件合计超过 100 MB / total exceeds {WHOLE_LIMIT} bytes"), "压缩或删减资源 / reduce bundled assets");
                return;
            }
        }
    }
}
