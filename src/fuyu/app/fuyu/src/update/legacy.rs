use std::{io, path::Path};

use app_market::update::Fetch;
use app_migrate::{package::{self, Package}, rollback::{self, Contents, Installer, Prepared}};
use semver::Version;
use tempfile::TempDir;

use super::{Setup, desk::PLATFORMS, guard, setup::TAG};
use crate::words::Lang;

const MAX_BYTES: u64 = 300 << 20;
const RELEASES: &str = "https://github.com/TixXin/fuyu/releases/download";

pub struct Download {
    folder: TempDir,
    name: &'static str,
    version: Version,
    signature: String,
}

fn selected(text: &str, version: &Version, platforms: &[&str]) -> Option<Installer> {
    let manifest = serde_json::from_str::<serde_json::Value>(text).ok()?;
    let found = manifest["version"].as_str()?;
    if Version::parse(found.strip_prefix('v').unwrap_or(found)).ok()? != *version {
        return None;
    }
    platforms.iter().find_map(|platform| rollback::installer_of(text.as_bytes(), platform))
}

fn name(setup: &Setup) -> Result<&'static str, String> {
    if setup.portable {
        return Err("请手动更换程序 / Replace this copy manually".into());
    }
    if cfg!(target_os = "macos") {
        return Ok("legacy.app.tar.gz");
    }
    match package::of(&setup.install) {
        Package::Msi => Ok("legacy.msi"),
        Package::Installer => Ok("legacy.exe"),
        _ => Err("这种安装方式无法自动退回 / Automatic rollback is unavailable for this installation".into()),
    }
}

pub fn download(setup: &Setup, fetch: &dyn Fetch, version: Version) -> Result<Download, String> {
    if version.cmp_precedence(&Version::new(0, 3, 11)).is_lt() {
        return Err("最低可退到 0.3.11 / The oldest supported version is 0.3.11".into());
    }
    let name = name(setup)?;
    let platforms = guard::platforms(&setup.install, &PLATFORMS);
    let address = format!("{RELEASES}/{TAG}{version}/latest.json");
    let urls = std::iter::once(address.clone()).chain(setup.endpoints.mirrors.iter().map(|mirror| format!("{mirror}{address}")));
    let installer = urls.filter_map(|url| fetch.text(&url).ok()).find_map(|text| selected(&text, &version, platforms))
        .ok_or("没找到所选版本 / The selected version was not found")?;
    let suffix = name.trim_start_matches("legacy");
    let path = installer.url.split(['?', '#']).next().unwrap_or_default();
    if !path.to_ascii_lowercase().ends_with(suffix) {
        return Err("安装包类型不符 / Wrong installer type".into());
    }
    let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
    let file = folder.path().join(name);
    fetch.file(&installer.url, &file, 0, MAX_BYTES)?;
    let download = Download { folder, name, version, signature: installer.signature };
    download.verify(setup)?;
    Ok(download)
}

impl Download {
    fn verify(&self, setup: &Setup) -> Result<(), String> {
        if self.name != name(setup)? {
            return Err("安装方式已变 / Installation type changed".into());
        }
        let file = self.folder.path().join(self.name);
        let info = file.symlink_metadata().map_err(|error| error.to_string())?;
        if !info.is_file() || info.len() > MAX_BYTES {
            return Err("安装包不可用 / Invalid installer".into());
        }
        let bytes = std::fs::read(file).map_err(|error| error.to_string())?;
        rollback::verify(&bytes, &self.signature, &setup.key, &self.version.to_string())
    }

    pub fn install(
        &self, setup: &Setup, prepared: &Prepared, home: &Path, data: &Path,
        run_without_restart: impl FnOnce(&Path) -> io::Result<bool>,
    ) -> io::Result<bool> {
        prepared.install(home, data, || {
            self.verify(setup).map_err(io::Error::other)?;
            run_without_restart(&self.folder.path().join(self.name))
        })
    }
}

pub fn summary(counts: &Contents, lang: Lang) -> String {
    let zh = lang == Lang::Zh;
    let mut lines = Vec::new();
    for (chinese, english, count) in [
        ("待办", "Tasks", counts.todos),
        ("笔记", "Notes", counts.notes),
        ("短语", "Snippets", counts.phrases),
        ("剪贴板收藏", "Clipboard favorites", counts.favorites),
        ("网址收藏", "Bookmarks", counts.links),
    ] {
        let unchanged = if zh { "保留旧版内容" } else { "Keep the old data" };
        let label = if zh { chinese } else { english };
        lines.push(format!("{label}  {}", count.map_or_else(|| unchanged.to_owned(), |count| count.to_string())));
    }
    if counts.manual_clipboard {
        lines.push(if zh {
            "请在旧版里手动导入副本中的 fuyu-clipboard.json".into()
        } else {
            "Import fuyu-clipboard.json from the copy in the old app.".into()
        });
    }
    if counts.skipped_images > 0 {
        lines.push(if zh {
            format!("本次未带回 {} 张收藏图片", counts.skipped_images)
        } else {
            format!("{} favorite images will not be transferred", counts.skipped_images)
        });
    }
    lines.push(if zh {
        "其余数据保留旧版内容。恢复后，旧版会关闭自动更新。".into()
    } else {
        "Other data stays as it was. Automatic updates will be off after the restore.".into()
    });
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_selected_version_and_installation_type_must_both_match() {
        let text = r#"{"version":"v0.4.2","platforms":{"windows-x86_64-msi":{"signature":"s","url":"https://example.org/fuyu.msi"}}}"#;
        let version = Version::new(0, 4, 2);
        let platforms = ["windows-x86_64-msi"];
        assert!(selected(text, &version, &platforms).is_some());
        assert!(selected(text, &version, &["windows-x86_64-nsis"]).is_none());
        assert!(selected(text, &Version::new(0, 4, 1), &platforms).is_none());
    }

    #[test]
    fn the_review_distinguishes_zero_items_from_a_plugin_that_never_imported() {
        let contents = Contents {
            todos: Some(0), notes: None, phrases: Some(2), favorites: Some(4), links: Some(5), skipped_images: 1, manual_clipboard: false,
        };
        let review = summary(&contents, Lang::Zh);
        assert!(review.contains("待办  0") && review.contains("笔记  保留旧版内容"));
        assert!(summary(&contents, Lang::En).contains("Clipboard favorites  4"));
    }
}
