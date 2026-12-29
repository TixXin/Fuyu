use std::{path::Path, time::Duration};

use app_kernel::{Holder, Kernel, Package, Plugin, Status};
use app_market::{backup::Trouble, update::{Offer, Plan, preflight}};
use app_migrate::package::{self, Package as Kind};
use futures::executor::block_on;
use semver::Version;

use crate::{backup::room, engine::Engine};

pub type Held = tokio::sync::OwnedRwLockWriteGuard<()>;

const BUSY: &str = "正在备份或更改插件，请稍后重试 / Backup or plugin changes in progress. Try again later.";

pub fn platforms<'a>(install: &Path, usual: &'a [&'a str]) -> &'a [&'a str] {
    if cfg!(windows) && package::of(install) == Kind::Msi {
        &["windows-x86_64-msi"]
    } else {
        usual
    }
}

pub fn matches_install(install: &Path, offer: &Offer) -> bool {
    if !cfg!(windows) {
        return true;
    }
    let extension = match package::of(install) {
        Kind::Msi => ".msi",
        Kind::Installer | Kind::Unknown => ".exe",
        Kind::Portable | Kind::Store => return false,
    };
    offer.file_name().is_some_and(|name| name.to_ascii_lowercase().ends_with(extension))
}

fn companions(offer: &Offer, installed: &[Plugin]) -> Result<(), String> {
    for (id, least) in &offer.companions {
        let present = installed.iter().find(|plugin| plugin.id.as_ref() == id.as_str());
        if !present.is_some_and(|plugin| Version::parse(&plugin.version).is_ok_and(|v| v.cmp_precedence(least).is_ge())) {
            return Err(format!("请先备齐插件 / Required plugin: {id} ≥ {least}"));
        }
    }
    for plugin in installed {
        let id = &plugin.id;
        if matches!(plugin.status, Status::Updating | Status::Starting) {
            return Err(format!("{id}: {BUSY}"));
        }
        let package = Package::read(&plugin.folder).map_err(|_| format!("{id} 缺少可用的包 / Missing plugin package"))?;
        let fits = package.manifest.extra.get("min_fuyu").is_none_or(|min| {
            min.as_str().and_then(|min| Version::parse(min).ok())
                .is_some_and(|min| offer.version.cmp_precedence(&min).is_ge())
        });
        if !fits || !package.runs_here() || package.id != plugin.id || package.manifest.version != plugin.version
            || package.manifest.runtime != plugin.runtime
        {
            return Err(format!("{id} 与目标版本不匹配 / Incompatible plugin package"));
        }
    }
    Ok(())
}

fn agrees(kernel: &Kernel, plugin: &Plugin, version: &Version) -> Result<(), String> {
    if !matches!(plugin.status, Status::Running) {
        return Ok(());
    }
    let Some(manifest) = &plugin.manifest else { return Ok(()) };
    let Some(guard) = manifest.extra.get("restart_guard") else { return Ok(()) };
    let service = guard.as_str().filter(|name| manifest.provides.iter().any(|id| id == *name))
        .ok_or_else(|| format!("{} 重启检查无效 / Invalid restart guard", plugin.id))?;
    if !matches!(kernel.holder(service), Holder::Plugin(id) if id == plugin.id.as_ref()) {
        return Err(format!("{} 无法确认能否重启 / Restart guard unavailable", plugin.id));
    }
    let request = serde_json::json!({"target": version}).to_string().into_bytes();
    let answer = block_on(kernel.call(service, "can_restart", request, Duration::from_secs(3)));
    match answer.ok().and_then(|bytes| serde_json::from_slice::<bool>(&bytes).ok()) {
        Some(true) => Ok(()),
        _ => Err(format!("{} 尚未同意重启，请稍后重试 / Not ready to restart. Try again later.", plugin.id)),
    }
}

pub fn prepare(engine: &Engine, offer: &Offer, plan: &Plan) -> Result<Held, String> {
    if !matches_install(&plan.install, offer) {
        return Err("安装方式已变，请重新检查更新 / Installation type changed. Check again.".into());
    }
    let kernel = engine.kernel();
    let held = block_on(kernel.prepare_backup())?.ok_or(BUSY)?;
    if engine.stall().is_some_and(|stall| stall.market.shelf().items.iter().any(|item| item.doing.is_some())) {
        return Err(BUSY.into());
    }
    let installed = kernel.plugins();
    companions(offer, &installed)?;
    preflight(plan, &room).map_err(|trouble| match trouble {
        Trouble::NoRoom { short } => format!("磁盘空间还差 {} MiB / Free another {} MiB", short.div_ceil(1 << 20), short.div_ceil(1 << 20)),
        _ => format!("暂时无法更新 / Cannot update yet: {trouble}"),
    })?;
    for plugin in &installed {
        agrees(&kernel, plugin, &offer.version)?;
    }
    Ok(held)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer() -> Offer {
        Offer {
            version: Version::new(2, 0, 0),
            notes: String::new(),
            published_at: None,
            changelog: Default::default(),
            url: "https://example.org/update.exe".into(),
            signature: String::new(),
            companions: Default::default(),
        }
    }

    #[test]
    fn an_empty_install_needs_no_default_plugins_but_a_missing_requirement_stops_the_switch() {
        let mut next = offer();
        assert!(companions(&next, &[]).is_ok());
        next.companions.insert("@sample/one".into(), Version::new(3, 0, 0));
        assert!(companions(&next, &[]).unwrap_err().contains("@sample/one"));
    }

    #[test]
    fn the_two_runtimes_must_have_their_own_entry_and_cannot_be_mid_update() {
        for (runtime, entry) in [("rust", "plugin.wasm"), ("node", "plugin.mjs")] {
            let folder = tempfile::tempdir().unwrap();
            let text = format!(r#"
                id = "@sample/one"
                runtime = "{runtime}"
                version = "1.0.0"
                license = "MIT"
                title = {{ zh = "示例", en = "Example" }}
                summary = {{ zh = "示例", en = "Example" }}
                icon = "test"
            "#);
            std::fs::write(folder.path().join("plugin.toml"), text).unwrap();
            let file = folder.path().join(entry);
            std::fs::write(&file, "sample").unwrap();
            let package = Package::read(folder.path()).unwrap();
            let mut plugins = [Plugin {
                runtime: package.manifest.runtime,
                id: package.id,
                version: "1.0.0".into(),
                official: false,
                source: app_kernel::Source::Market,
                since: 1,
                manifest: Some(package.manifest),
                folder: folder.path().to_owned(),
                status: Status::Running,
                slowed: false,
            }];
            assert!(companions(&offer(), &plugins).is_ok());
            plugins[0].status = Status::Updating;
            assert!(companions(&offer(), &plugins).unwrap_err().contains(BUSY));
            plugins[0].status = Status::Running;
            std::fs::remove_file(file).unwrap();
            assert!(companions(&offer(), &plugins).is_err());
        }
    }

    #[cfg(windows)]
    #[test]
    fn msi_never_uses_the_exe_fallback_and_store_does_not_check() {
        let folder = tempfile::tempdir().unwrap();
        let app = folder.path();
        let mut next = offer();
        std::fs::write(app.join("fuyu-msi.txt"), "").unwrap();
        assert_eq!(platforms(app, &["windows-x86_64"]), ["windows-x86_64-msi"]);
        assert!(!matches_install(app, &next));
        next.url = "https://example.org/update.msi".into();
        assert!(matches_install(app, &next));
        std::fs::write(app.join("AppxManifest.xml"), "").unwrap();
        assert!(!matches_install(app, &next));
        assert_eq!(package::of(app), Kind::Store);
    }
}
