use std::{
    collections::HashSet,
    path::{Component, Components, Path, PathBuf},
};

use super::stat::volume_root;

const MAX_LINKS: usize = 64;

pub type Plain = HashSet<PathBuf>;

#[derive(Clone, Default)]
pub struct Leads {
    pub remote: bool,
    pub real: Option<PathBuf>,
}

pub struct Ways<'a> {
    pub remote: &'a dyn Fn(&Path) -> bool,
    pub link: &'a dyn Fn(&Path) -> Option<PathBuf>,
    pub shortcut: &'a dyn Fn(&Path) -> Vec<PathBuf>,
}

enum Step {
    Link(PathBuf),
    Network(PathBuf),
    End(PathBuf),
}

struct End {
    at: PathBuf,
    far: bool,
    followed: bool,
}

pub fn is_shortcut(path: &Path) -> bool {
    path.extension()
        .is_some_and(|end| end.eq_ignore_ascii_case("lnk"))
}

impl Ways<'_> {
    pub fn follow(&self, path: &Path, plain: &mut Plain) -> Leads {
        let Some(end) = self.walk(path, true, plain) else {
            return Leads::default();
        };
        Leads {
            remote: end.far || self.shortcut_leads_away(&end.at, plain),
            real: end.followed.then_some(end.at),
        }
    }

    fn shortcut_leads_away(&self, path: &Path, plain: &mut Plain) -> bool {
        let mut waiting = vec![path.to_path_buf()];
        for _ in 0..MAX_LINKS {
            let Some(at) = waiting.pop() else {
                return false;
            };
            for target in (self.shortcut)(&at) {
                let read = is_shortcut(&target) || volume_root(&target) == volume_root(&at);
                match self.walk(&target, read, plain) {
                    Some(end) if end.far => return true,
                    Some(end) if read => waiting.push(end.at),
                    _ => {}
                }
            }
        }
        !waiting.is_empty()
    }

    fn walk(&self, path: &Path, read: bool, plain: &mut Plain) -> Option<End> {
        let mut path = path.to_path_buf();
        for turn in 0..=MAX_LINKS {
            let (at, far) = match self.step(&path, read, plain) {
                Step::Link(next) => {
                    path = next;
                    continue;
                }
                Step::Network(at) => (at, true),
                Step::End(at) => (at, false),
            };
            let followed = turn > 0;
            return Some(End { at, far, followed });
        }
        None
    }

    fn step(&self, path: &Path, read: bool, plain: &mut Plain) -> Step {
        let mut at = PathBuf::new();
        let mut at_root = true;
        let mut parts = path.components();
        while let Some(part) = parts.next() {
            match part {
                Component::CurDir => continue,
                Component::ParentDir => {
                    at.pop();
                    continue;
                }
                Component::Prefix(_) => {
                    at.push(part);
                    let mut rest = parts.clone();
                    if let Some(Component::RootDir) = rest.next() {
                        at.push(Component::RootDir);
                        parts = rest;
                    }
                }
                Component::RootDir => at.push(part),
                Component::Normal(_) => {
                    at.push(part);
                    at_root = false;
                }
            }
            if plain.contains(&at) {
                continue;
            }
            if (self.remote)(&at) {
                return Step::Network(joined(at, parts.as_path()));
            }
            if !read && !at_root {
                continue;
            }
            if let Some(target) = (self.link)(&at) {
                if at_root {
                    return Step::Link(joined(target, &within_root(parts)));
                }
                at.pop();
                return Step::Link(joined(at.join(target), parts.as_path()));
            }
            plain.insert(at.clone());
        }
        Step::End(at)
    }
}

fn within_root(parts: Components<'_>) -> PathBuf {
    let mut clean = PathBuf::new();
    for part in parts {
        match part {
            Component::CurDir | Component::Prefix(_) | Component::RootDir => {}
            Component::ParentDir => {
                clean.pop();
            }
            Component::Normal(_) => clean.push(part),
        }
    }
    clean
}

fn joined(base: PathBuf, rest: &Path) -> PathBuf {
    if rest.as_os_str().is_empty() {
        base
    } else {
        base.join(rest)
    }
}
