use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

use aws_lc_rs::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};

use super::{
    Backups, MOST_TRIES, Reason, Stuck, Trouble, at, files,
    scan::{Scene, leads_through_a_link, scan},
    store::Manifest,
};

const WANTED: &str = "wanted.json";
const SWAP: &str = "swap.json";
const RESTORING: &str = ".restoring";
const ASIDE: &str = "set-aside-";

#[derive(Serialize, Deserialize)]
struct Wanted {
    name: String,
    #[serde(default)]
    request: Option<String>,
    #[serde(default)]
    tries: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Phase {
    Out,
    In,
    Done,
    Back,
    Undone,
}

#[derive(Serialize, Deserialize)]
struct Swap {
    name: String,
    #[serde(default)]
    request: Option<String>,
    before: String,
    phase: Phase,
    out: Vec<String>,
    r#in: Vec<String>,
}

impl Backups<'_> {
    fn fresh(&self) -> PathBuf {
        self.root.join(RESTORING).join("new")
    }

    fn old(&self) -> PathBuf {
        self.root.join(RESTORING).join("old")
    }

    pub(super) fn wanted_name(&self) -> Option<String> {
        files::read::<Wanted>(&self.root.join(WANTED)).ok().flatten().map(|wanted| wanted.name)
    }

    pub fn restoring(&self) -> Result<bool, Trouble> {
        Ok(files::is_there(&self.root.join(WANTED))? || files::is_there(&self.root.join(SWAP))?)
    }

    pub fn ask_restore(&self, name: &str) -> Result<(), Trouble> {
        self.manifest(name)?;
        let mut id = [0; 16];
        SystemRandom::new()
            .fill(&mut id)
            .map_err(|_| Trouble::Failed("could not number the restore request".into()))?;
        let wanted = Wanted {
            name: name.to_owned(),
            request: Some(format!("{:032x}", u128::from_le_bytes(id))),
            tries: 0,
        };
        let path = self.root.join(WANTED);
        files::write(&path, &wanted).map_err(at(&path))
    }

    pub fn cancel_restore(&self) -> Result<(), Trouble> {
        let path = self.root.join(WANTED);
        files::remove(&path).map_err(at(&path))
    }

    pub(super) fn finish_what_was_begun(&self) -> Result<Option<Result<String, Trouble>>, Stuck> {
        let path = self.root.join(SWAP);
        let swap = files::read::<Swap>(&path)
            .map_err(|error| Stuck(format!("{}: {error}", path.display())))?;
        let Some(swap) = swap else {
            let _ = self.clear_the_way();
            self.forget_half_made();
            return Ok(None);
        };
        if matches!(swap.phase, Phase::Done | Phase::Undone)
            && let Ok(Some(next)) = files::read::<Wanted>(&self.root.join(WANTED))
            && (next.request != swap.request || next.name != swap.name)
        {
            self.close(&swap);
            if !path.try_exists().map_err(|error| Stuck(error.to_string()))? {
                return Ok(None);
            }
            return Err(Stuck("the previous restore could not be cleared".into()));
        }
        self.go_on(swap).map(Some)
    }

    fn clear_the_way(&self) -> Result<(), Trouble> {
        let restoring = self.root.join(RESTORING);
        if files::is_there(&self.old())? {
            let mut number = self.now_ms;
            let mut aside = self.root.join(format!("{ASIDE}{number}"));
            while files::is_there(&aside)? {
                number += 1;
                aside = self.root.join(format!("{ASIDE}{number}"));
            }
            return files::rename(&restoring, &aside).map_err(at(&restoring));
        }
        files::remove_folder(&restoring).map_err(at(&restoring))
    }

    pub(super) fn restore_if_asked(
        &self,
        version: &str,
    ) -> Result<Option<Result<String, Trouble>>, Stuck> {
        let path = self.root.join(WANTED);
        let mut wanted = match files::read::<Wanted>(&path) {
            Ok(None) => return Ok(None),
            Ok(Some(wanted)) if wanted.tries < MOST_TRIES => wanted,
            Ok(Some(_)) => {
                let _ = files::remove(&path);
                let why = "it was tried and stopped halfway each time";
                return Ok(Some(Err(Trouble::Failed(why.into()))));
            }
            Err(error) => {
                let _ = files::remove(&path);
                return Ok(Some(Err(at(&path)(error))));
            }
        };
        wanted.tries += 1;
        if let Err(error) = files::write(&path, &wanted) {
            return Ok(Some(Err(at(&path)(error))));
        }
        let swap = match self.prepare(&wanted, version) {
            Ok(swap) => swap,
            Err(trouble) => {
                if files::remove(&self.root.join(SWAP)).is_ok() {
                    let _ = self.clear_the_way();
                }
                if !matches!(trouble, Trouble::Failed(_)) || wanted.tries >= MOST_TRIES {
                    let _ = files::remove(&path);
                }
                return Ok(Some(Err(trouble)));
            }
        };
        self.go_on(swap).map(Some)
    }

    fn prepare(&self, wanted: &Wanted, version: &str) -> Result<Swap, Trouble> {
        let name = wanted.name.as_str();
        let manifest = self.manifest(name)?;
        self.verify(&manifest)?;
        self.needs(Self::total(&manifest))?;
        let before = self.make_keeping(version, Reason::BeforeRestore, None, Some(name))?;
        self.verify(&self.manifest(&before)?)?;
        self.needs(Self::total(&manifest))?;
        (self.beat)("saved");
        let r#in = self.stage(&manifest)?;
        for path in &r#in {
            if leads_through_a_link(self.data, path)? {
                return Err(Trouble::Refused(format!("{path} leads through a link")));
            }
        }
        let scene = scan(self.data).map_err(at(self.data))?;
        self.is_saved(&before, &scene)?;
        let mut out: BTreeSet<String> = scene.files.into_keys().chain(scene.empty).collect();
        for path in &r#in {
            if self.data.join(path).is_file() {
                out.insert(path.clone());
            }
        }
        let swap = Swap {
            name: name.to_owned(),
            request: wanted.request.clone(),
            before,
            phase: Phase::Out,
            out: out.into_iter().collect(),
            r#in,
        };
        (self.beat)("journal");
        self.note(&swap)?;
        Ok(swap)
    }

    fn is_saved(&self, before: &str, scene: &Scene) -> Result<(), Trouble> {
        let saved = self.manifest(before)?;
        if saved.empty != scene.empty {
            return Err(Trouble::Failed("the snapshot directories changed while saving".into()));
        }
        let sizes = saved.files.iter().map(|file| (&file.path, file.size));
        let saved: BTreeMap<&String, u64> = sizes.collect();
        for (path, size) in &scene.files {
            if saved.get(path) != Some(size) && !scene.is_shared_memory(self.data, path)? {
                return Err(Trouble::Failed(format!("{path} was not saved first")));
            }
        }
        Ok(())
    }

    fn stage(&self, manifest: &Manifest) -> Result<Vec<String>, Trouble> {
        let fresh = self.fresh();
        self.clear_the_way()?;
        files::folder(&fresh).map_err(at(&fresh))?;
        let mut staged = Vec::new();
        for file in &manifest.files {
            if !super::names::is_ours(&file.path) {
                continue;
            }
            (self.beat)("stage");
            let to = fresh.join(&file.path);
            if let Some(parent) = to.parent() {
                files::folder(parent).map_err(at(parent))?;
            }
            let content = self.content(&file.sha256);
            let seen = files::copy(&content, &to).map_err(at(&content))?;
            let again = files::look(&to).map_err(at(&to))?;
            if seen.sum != file.sha256 || again.sum != file.sha256 {
                return Err(Trouble::Damaged(file.path.clone()));
            }
            staged.push(file.path.clone());
        }
        for path in &manifest.empty {
            let to = fresh.join(path);
            files::folder(&to).map_err(at(&to))?;
            staged.push(path.clone());
        }
        Ok(staged)
    }

    fn note(&self, swap: &Swap) -> Result<(), Trouble> {
        let path = self.root.join(SWAP);
        files::write(&path, swap).map_err(at(&path))
    }

    fn turn(&self, swap: &mut Swap, phase: Phase) -> Result<(), Trouble> {
        swap.phase = phase;
        (self.beat)("phase");
        self.note(swap)
    }

    fn go_on(&self, mut swap: Swap) -> Result<Result<String, Trouble>, Stuck> {
        let failed = match swap.phase {
            Phase::Back | Phase::Undone => {
                Some(Trouble::Failed("it was stopped while going back".into()))
            }
            Phase::Out | Phase::In | Phase::Done => self.forward(&mut swap).err(),
        };
        if let Some(trouble) = failed {
            self.back(&mut swap)
                .map_err(|stuck| Stuck(format!("{trouble}; and going back stopped at {stuck}")))?;
            self.close(&swap);
            return Ok(Err(trouble));
        }
        self.close(&swap);
        Ok(Ok(swap.name))
    }

    fn forward(&self, swap: &mut Swap) -> Result<(), Trouble> {
        let (fresh, old) = (self.fresh(), self.old());
        if swap.phase == Phase::Out {
            for path in &swap.out {
                self.pass(&self.data.join(path), &old.join(path))?;
            }
            self.drop_empty(&swap.out);
            self.turn(swap, Phase::In)?;
        }
        if swap.phase == Phase::In {
            for path in &swap.r#in {
                self.pass(&fresh.join(path), &self.data.join(path))?;
            }
            self.turn(swap, Phase::Done)?;
        }
        Ok(())
    }

    fn back(&self, swap: &mut Swap) -> Result<(), Trouble> {
        let (fresh, old) = (self.fresh(), self.old());
        if swap.phase != Phase::Undone {
            self.turn(swap, Phase::Back)?;
            for path in &swap.r#in {
                let never_left = swap.out.contains(path) && !files::is_there(&old.join(path))?;
                let is_staged = files::is_there(&fresh.join(path))?;
                if !never_left && !is_staged && files::is_there(&self.data.join(path))? {
                    self.pass(&self.data.join(path), &fresh.join(path))?;
                }
            }
            self.drop_empty(&swap.r#in);
            for path in &swap.out {
                if files::is_there(&old.join(path))? {
                    self.pass(&old.join(path), &self.data.join(path))?;
                }
            }
            self.turn(swap, Phase::Undone)?;
        }
        Ok(())
    }

    fn pass(&self, from: &Path, to: &Path) -> Result<(), Trouble> {
        match (files::is_there(from)?, files::is_there(to)?) {
            (true, false) => {
                (self.beat)("pass");
                if let Some(parent) = to.parent() {
                    files::folder(parent).map_err(at(parent))?;
                }
                files::rename(from, to).map_err(at(from))
            }
            (false, true) => Ok(()),
            (true, true) => Err(Trouble::Failed(format!("{} is in the way", to.display()))),
            (false, false) => Err(Trouble::Failed(format!("{} is gone", from.display()))),
        }
    }

    fn drop_empty(&self, paths: &[String]) {
        let mut folders = BTreeSet::new();
        for path in paths {
            folders.extend(path.match_indices('/').map(|(end, _)| &path[..end]));
        }
        for folder in folders.into_iter().rev() {
            let _ = fs::remove_dir(self.data.join(folder));
        }
    }

    fn close(&self, swap: &Swap) {
        let wanted = self.root.join(WANTED);
        let Ok(pending) = files::read::<Wanted>(&wanted) else {
            return;
        };
        if let Some(pending) = pending
            && pending.request == swap.request
            && pending.name == swap.name
            && (swap.phase == Phase::Done || pending.tries >= MOST_TRIES)
            && files::remove(&wanted).is_err()
        {
            return;
        }
        if files::settle(&self.root).is_err() {
            return;
        }
        (self.beat)("close");
        let gone: io::Result<()> = files::remove_folder(&self.root.join(RESTORING));
        if gone.is_ok() {
            (self.beat)("closed");
            let _ = files::remove(&self.root.join(SWAP));
        }
    }
}
