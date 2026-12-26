use std::{
    collections::BTreeSet,
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant, UNIX_EPOCH},
};

use app_system_base::{Error, Result, path::to_slash, place, trace::Touch};
use fuyu_system_data::scan::{Branch, MAX_PATTERNS, MAX_VISITED, Tree, TreePage};

use super::{Scan, glob::Pattern};

const PAGE: usize = 500;
const BUDGET: Duration = Duration::from_secs(60);

struct Filter {
    include: Vec<Pattern>,
    exclude: Vec<Pattern>,
}

impl Filter {
    fn new(request: &Tree) -> Result<Self> {
        if request.include.len() + request.exclude.len() > MAX_PATTERNS {
            return Err(Error::invalid(format!(
                "a tree takes at most {MAX_PATTERNS} patterns"
            )));
        }
        let read = |written: &[String]| -> Result<Vec<Pattern>> {
            written.iter().map(|one| Pattern::new(one)).collect()
        };
        Ok(Self {
            include: read(&request.include)?,
            exclude: read(&request.exclude)?,
        })
    }

    fn left_out(&self, path: &str) -> bool {
        self.exclude.iter().any(|one| one.fits(path))
    }

    fn wanted(&self, path: &str) -> bool {
        self.include.is_empty() || self.include.iter().any(|one| one.fits(path))
    }
}

impl Scan {
    pub(super) fn walk(
        &self,
        owner: &str,
        request: &Tree,
        cancel: &AtomicBool,
        send: impl FnMut(TreePage) -> Result<()>,
    ) -> Result<()> {
        if cancel.load(Ordering::Relaxed) {
            return Ok(());
        }
        let filter = Filter::new(request)?;
        let places = &self.inner.places;
        let root = places.follow(owner, &request.path, Touch::Read)?.path;
        walk(&root, request, &filter, MAX_VISITED, cancel, send)
    }
}

fn names(
    listed: impl Iterator<Item = io::Result<fs::DirEntry>>,
    room: usize,
    cancel: &AtomicBool,
    began: Instant,
) -> io::Result<(BTreeSet<OsString>, bool)> {
    let mut names = BTreeSet::new();
    for entry in listed {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if began.elapsed() >= BUDGET {
            return Err(io::ErrorKind::TimedOut.into());
        }
        if names.len() == room {
            return Ok((names, true));
        }
        names.insert(entry?.file_name());
    }
    Ok((names, false))
}

fn walk(
    root: &Path,
    request: &Tree,
    filter: &Filter,
    limit: usize,
    cancel: &AtomicBool,
    mut send: impl FnMut(TreePage) -> Result<()>,
) -> Result<()> {
    let began = Instant::now();
    let mut page = TreePage::default();
    let mut visited = 0;
    let mut folders: Vec<(PathBuf, u32)> = vec![(PathBuf::new(), 1)];
    while let Some((folder, depth)) = folders.pop() {
        if cancel.load(Ordering::Relaxed) {
            return Ok(());
        }
        let full = root.join(&folder);
        let listed =
            fs::read_dir(&full).and_then(|entries| names(entries, limit - visited, cancel, began));
        let (listed, truncated) = match listed {
            Ok(listed) => listed,
            Err(error) if error.kind() == io::ErrorKind::TimedOut => {
                return Err(Error::timeout("the folder takes too long to list"));
            }
            Err(error) if folder.as_os_str().is_empty() => {
                return Err(place::failed(root, &error));
            }
            Err(_) => {
                page.unreadable.push(to_slash(&folder));
                continue;
            }
        };
        let mut below = Vec::new();
        for name in listed {
            if cancel.load(Ordering::Relaxed) {
                return Ok(());
            }
            if began.elapsed() > BUDGET {
                return Err(Error::timeout("the folder takes too long to list"));
            }
            visited += 1;
            let relative = folder.join(name);
            let path = to_slash(&relative);
            if filter.left_out(&path) {
                continue;
            }
            let Ok(found) = fs::symlink_metadata(root.join(&relative)) else {
                continue;
            };
            let kind = found.file_type();
            let dir = kind.is_dir();
            if dir && (request.max_depth == 0 || depth < request.max_depth) {
                below.push((relative, depth + 1));
            }
            if (dir && !request.folders) || !filter.wanted(&path) {
                continue;
            }
            let modified_ms = found
                .modified()
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |since| since.as_millis() as u64);
            if modified_ms < request.modified_since_ms {
                continue;
            }
            page.entries.push(Branch::new()
                .with_path(path)
                .with_dir(dir)
                .with_link(kind.is_symlink())
                .with_size(if dir { 0 } else { found.len() })
                .with_modified_ms(modified_ms));
            if page.entries.len() == PAGE {
                if cancel.load(Ordering::Relaxed) {
                    return Ok(());
                }
                send(std::mem::take(&mut page))?;
            }
        }
        if truncated {
            page.truncated = true;
            break;
        }
        folders.extend(below.into_iter().rev());
    }
    if cancel.load(Ordering::Relaxed) {
        return Ok(());
    }
    send(page)
}

#[cfg(test)]
mod tests {
    use app_system_base::test_dir::TestDir;

    use super::*;

    #[test]
    fn a_tree_that_is_too_large_stops_and_says_so_and_a_dropped_one_says_nothing() {
        let dir = TestDir::new("tree-limit");
        for name in ["a", "b", "c"] {
            fs::write(dir.join(name), name).expect("write");
        }
        let request = Tree::default();
        let filter = Filter::new(&request).expect("no patterns");
        let cancel = AtomicBool::new(false);
        let mut read = 0;
        let listed = fs::read_dir(dir.path()).unwrap().inspect(|_| read += 1);
        let (limited, more) = names(listed, 1, &cancel, Instant::now()).unwrap();
        assert!(more);
        assert_eq!((limited.len(), read), (1, 2));
        let mut pages = Vec::new();
        walk(dir.path(), &request, &filter, 2, &cancel, |page| {
            pages.push(page);
            Ok(())
        })
        .expect("walked");
        assert_eq!(pages.len(), 1);
        assert!(pages[0].truncated);
        assert_eq!(pages[0].entries.len(), 2);
        cancel.store(true, Ordering::Relaxed);
        walk(
            &dir.join("never-opened"),
            &request,
            &filter,
            2,
            &cancel,
            |_| panic!("nobody is listening"),
        )
        .expect("a cancelled tree never opens its root");
        walk(dir.path(), &request, &filter, 2, &cancel, |_| {
            panic!("nobody is listening")
        })
        .expect("stopped");
    }
}
