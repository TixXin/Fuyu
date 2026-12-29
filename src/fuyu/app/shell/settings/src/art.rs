use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use app_kernel::{Plugin, Source, Status};
use app_kit::{has_icon, icon::IconSource};
use fuyu_api::Manifest;
use serde_json::Value;

const BIGGEST_ICON: u64 = 1 << 20;

pub(crate) type Previews = BTreeMap<String, Arc<[u8]>>;

struct Held {
    version: String,
    folder: PathBuf,
    since: u64,
    icon: Option<Option<IconSource>>,
    previews: Option<Previews>,
}

#[derive(Default)]
pub(crate) struct Art(Mutex<HashMap<String, Held>>);

impl Held {
    fn of(plugin: &Plugin) -> Self {
        Self { version: plugin.version.clone(), folder: plugin.folder.clone(), since: plugin.since, icon: None, previews: None }
    }

    fn is_of(&self, plugin: &Plugin) -> bool {
        self.version == plugin.version && self.since == plugin.since && self.folder == plugin.folder
    }
}

impl Art {
    fn all(&self) -> MutexGuard<'_, HashMap<String, Held>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn held<T: Clone>(&self, plugin: &Plugin, part: fn(&mut Held) -> &mut Option<T>, read: impl FnOnce() -> T) -> T {
        if matches!(plugin.source, Source::Developer(_)) || matches!(plugin.status, Status::Updating) {
            return read();
        }
        let kept = self.all().get_mut(plugin.id.as_ref()).filter(|held| held.is_of(plugin)).and_then(|held| part(held).clone());
        if let Some(kept) = kept {
            return kept;
        }
        let made = read();
        let mut all = self.all();
        let held = all.entry(plugin.id.to_string()).or_insert_with(|| Held::of(plugin));
        if !held.is_of(plugin) {
            *held = Held::of(plugin);
        }
        *part(held) = Some(made.clone());
        made
    }

    pub(crate) fn icon(&self, plugin: &Plugin, manifest: &Manifest) -> Option<IconSource> {
        self.held(plugin, |held| &mut held.icon, || icon(&plugin.folder, manifest))
    }

    pub(crate) fn previews(&self, plugin: &Plugin, manifest: &Manifest) -> Previews {
        self.held(plugin, |held| &mut held.previews, || previews(&plugin.folder, manifest))
    }

    pub(crate) fn keep(&self, plugins: &[Plugin]) {
        let installed: HashSet<&str> = plugins.iter().map(|plugin| plugin.id.as_ref()).collect();
        self.all().retain(|id, _| installed.contains(id.as_str()));
    }
}

fn icon(folder: &Path, manifest: &Manifest) -> Option<IconSource> {
    if has_icon(&manifest.icon) {
        return Some(IconSource::Name(manifest.icon.clone().into()));
    }
    let relative = Path::new(&manifest.icon);
    let inside = relative
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    let file = folder.join(relative);
    let small =
        std::fs::metadata(&file).is_ok_and(|meta| meta.is_file() && meta.len() <= BIGGEST_ICON);
    let is_svg = relative
        .extension()
        .is_some_and(|ending| ending.eq_ignore_ascii_case("svg"));
    (inside && small && is_svg)
        .then(|| std::fs::read(file).ok())
        .flatten()
        .map(|bytes| IconSource::Svg(bytes.into()))
}

fn previews(folder: &Path, manifest: &Manifest) -> Previews {
    let mut images = BTreeMap::new();
    let paths = manifest.settings.iter().flat_map(|s| &s.options)
        .filter_map(|opt| opt.get("preview").and_then(Value::as_str));
    for path in paths.take(64) {
        if !path.starts_with("assets/") || !path.ends_with(".svg") || path.contains(['\\', ':'])
            || path.split('/').any(|s| matches!(s, "" | "." | "..")) {
            continue;
        }
        let Ok(file) = folder.join(path).canonicalize() else { continue };
        if folder.canonicalize().is_ok_and(|root| file.starts_with(root.join("assets")))
            && file.metadata().is_ok_and(|meta| meta.is_file() && meta.len() <= 256 * 1024)
            && let Ok(svg) = std::fs::read(file) {
            images.insert(path.to_owned(), Arc::from(svg));
        }
    }
    images
}

#[cfg(test)]
mod tests {
    use fuyu_api::PluginRuntime;

    use super::*;
    use crate::tests::words;

    fn plugin(folder: &Path, version: &str, source: Source) -> (Plugin, Arc<Manifest>) {
        let same = words("同名", "Same");
        let manifest = Arc::new(Manifest::new("@demo/a".into(), version.into(), "MIT".into(), same.clone(), same, "icon.svg".into()));
        let plugin = Plugin {
            runtime: PluginRuntime::Rust,
            id: "@demo/a".into(),
            version: version.into(),
            official: false,
            source,
            since: 0,
            manifest: Some(Arc::clone(&manifest)),
            folder: folder.to_owned(),
            status: Status::Running,
            slowed: false,
        };
        (plugin, manifest)
    }

    fn drawn(art: &Art, (plugin, manifest): &(Plugin, Arc<Manifest>)) -> Option<Vec<u8>> {
        match art.icon(plugin, manifest) {
            Some(IconSource::Svg(bytes)) => Some(bytes.to_vec()),
            _ => None,
        }
    }

    #[test]
    fn one_version_is_read_from_disk_once_and_a_new_one_again() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("icon.svg");
        std::fs::write(&file, "<svg>1</svg>").unwrap();
        let art = Art::default();
        let first = plugin(folder.path(), "1.0.0", Source::Market);
        assert_eq!(drawn(&art, &first).as_deref(), Some(b"<svg>1</svg>".as_slice()));
        std::fs::remove_file(&file).unwrap();
        assert_eq!(drawn(&art, &first).as_deref(), Some(b"<svg>1</svg>".as_slice()));
        std::fs::write(&file, "<svg>2</svg>").unwrap();
        let next = plugin(folder.path(), "2.0.0", Source::Market);
        assert_eq!(drawn(&art, &next).as_deref(), Some(b"<svg>2</svg>".as_slice()));
        art.keep(&[]);
        std::fs::remove_file(&file).unwrap();
        assert_eq!(drawn(&art, &next), None);
    }

    #[test]
    fn a_plugin_under_development_shows_its_latest_icon() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("icon.svg");
        let art = Art::default();
        let made = plugin(folder.path(), "1.0.0", Source::Developer("local".into()));
        for text in ["<svg>1</svg>", "<svg>2</svg>"] {
            std::fs::write(&file, text).unwrap();
            assert_eq!(drawn(&art, &made).as_deref(), Some(text.as_bytes()));
        }
    }
}
