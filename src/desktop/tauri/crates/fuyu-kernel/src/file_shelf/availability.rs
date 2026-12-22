use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::{mpsc, Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};

const PROBE_DEADLINE: Duration = Duration::from_millis(300);
const REACHABLE_TTL: Duration = Duration::from_secs(15);
const SLOW_VOLUME_BACKOFF: Duration = Duration::from_secs(30);
const MAX_CACHED_VOLUMES: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    Present,
    Missing,
    Unreachable,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CachedVolume {
    Reachable(Instant),
    Slow(Instant),
}

impl CachedVolume {
    fn until(self) -> Instant {
        match self {
            Self::Reachable(until) | Self::Slow(until) => until,
        }
    }
}

pub fn volume_root(path: &str) -> Option<String> {
    if let Some(rest) = path.strip_prefix("/Volumes/") {
        let volume = rest.split('/').find(|part| !part.is_empty())?;
        return Some(format!("/Volumes/{volume}"));
    }
    let path = path.replace('/', "\\").to_lowercase();
    if let Some(rest) = path.strip_prefix(r"\\") {
        let mut parts = rest.split('\\').filter(|part| !part.is_empty());
        let (server, share) = (parts.next()?, parts.next()?);
        return Some(format!(r"\\{server}\{share}\"));
    }
    let bytes = path.as_bytes();
    (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
        .then(|| format!(r"{}\", &path[..2]))
}

#[derive(Default)]
pub struct Availability {
    volumes: Mutex<HashMap<String, CachedVolume>>,
}

impl Availability {
    pub fn check(&self, paths: &[String]) -> HashMap<String, Presence> {
        let exists = |path: &str| Path::new(path).exists();
        self.check_with(paths, Instant::now, PROBE_DEADLINE, exists, exists)
    }

    fn check_with<F>(
        &self,
        paths: &[String],
        clock: impl Fn() -> Instant,
        wait: Duration,
        probe: F,
        exists: impl Fn(&str) -> bool,
    ) -> HashMap<String, Presence>
    where
        F: Fn(&str) -> bool + Send + Sync + Clone + 'static,
    {
        let roots: HashSet<String> = paths.iter().filter_map(|path| volume_root(path)).collect();
        let reachable = self.reachable_roots_with(roots, clock(), wait, probe.clone());
        let mut known: HashMap<String, Presence> = paths
            .iter()
            .map(|path| {
                let presence = match volume_root(path) {
                    Some(root) if !reachable.contains(&root) => Presence::Unreachable,
                    _ if exists(path) => Presence::Present,
                    _ => Presence::Missing,
                };
                (path.clone(), presence)
            })
            .collect();

        let doubtful: HashSet<String> = known
            .iter()
            .filter(|(_, presence)| **presence == Presence::Missing)
            .filter_map(|(path, _)| volume_root(path))
            .collect();
        if doubtful.is_empty() {
            return known;
        }
        self.forget(&doubtful);
        let still_reachable = self.reachable_roots_with(doubtful, clock(), wait, probe);
        for (path, presence) in &mut known {
            if *presence == Presence::Missing
                && volume_root(path).is_some_and(|root| !still_reachable.contains(&root))
            {
                *presence = Presence::Unreachable;
            }
        }
        known
    }

    fn forget(&self, roots: &HashSet<String>) {
        self.volumes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|root, _| !roots.contains(root));
    }

    fn reachable_roots_with<F>(
        &self,
        roots: HashSet<String>,
        now: Instant,
        wait: Duration,
        probe: F,
    ) -> HashSet<String>
    where
        F: Fn(&str) -> bool + Send + Sync + Clone + 'static,
    {
        let mut reachable = HashSet::new();
        let mut to_probe = Vec::new();
        {
            let mut volumes = self.volumes.lock().unwrap_or_else(PoisonError::into_inner);
            volumes.retain(|_, cached| cached.until() > now);
            for root in roots {
                match volumes.get(&root).copied() {
                    Some(CachedVolume::Reachable(_)) => {
                        reachable.insert(root);
                    }
                    Some(CachedVolume::Slow(_)) => {}
                    None => to_probe.push(root),
                }
            }
        }
        if to_probe.is_empty() {
            return reachable;
        }

        let (sender, receiver) = mpsc::channel();
        let mut pending: HashSet<String> = HashSet::new();
        for root in to_probe {
            let sender = sender.clone();
            let probe = probe.clone();
            pending.insert(root.clone());
            thread::spawn(move || {
                let exists = probe(&root);
                let _ = sender.send((root, exists));
            });
        }
        drop(sender);

        let deadline = Instant::now() + wait;
        let mut freshly_reachable = Vec::new();
        while !pending.is_empty() {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                break;
            };
            match receiver.recv_timeout(left) {
                Ok((root, exists)) => {
                    pending.remove(&root);
                    if exists {
                        reachable.insert(root.clone());
                        freshly_reachable.push(root);
                    }
                }
                Err(_) => break,
            }
        }

        let mut volumes = self.volumes.lock().unwrap_or_else(PoisonError::into_inner);
        for root in freshly_reachable {
            volumes.insert(root, CachedVolume::Reachable(now + REACHABLE_TTL));
        }
        for root in pending {
            volumes.insert(root, CachedVolume::Slow(now + SLOW_VOLUME_BACKOFF));
        }
        if volumes.len() > MAX_CACHED_VOLUMES {
            let mut order: Vec<(String, Instant)> = volumes
                .iter()
                .map(|(root, cached)| (root.clone(), cached.until()))
                .collect();
            order.sort_by(|left, right| left.1.cmp(&right.1).then_with(|| left.0.cmp(&right.0)));
            for (root, _) in order.into_iter().take(volumes.len() - MAX_CACHED_VOLUMES) {
                volumes.remove(&root);
            }
        }
        reachable
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        cell::Cell,
        sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        },
    };

    const TEST_WAIT: Duration = Duration::from_secs(10);

    #[test]
    fn reachable_volumes_hit_positive_cache_until_ttl_expires() {
        let availability = Availability::default();
        let probes = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&probes);
        let probe = move |_: &str| {
            count.fetch_add(1, Ordering::SeqCst);
            true
        };
        let roots = || HashSet::from([r"c:\".to_string()]);
        let t0 = Instant::now();

        assert!(availability.reachable_roots_with(roots(), t0, TEST_WAIT, probe.clone()).contains(r"c:\"));
        assert_eq!(probes.load(Ordering::SeqCst), 1);

        assert!(availability.reachable_roots_with(roots(), t0 + Duration::from_secs(10), TEST_WAIT, probe.clone()).contains(r"c:\"));
        assert_eq!(probes.load(Ordering::SeqCst), 1);

        assert!(availability.reachable_roots_with(roots(), t0 + REACHABLE_TTL, TEST_WAIT, probe.clone()).contains(r"c:\"));
        assert_eq!(probes.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn a_volume_unplugged_while_cached_is_unreachable_and_not_missing() {
        let availability = Availability::default();
        let t0 = Instant::now();
        let on_disk = "/Volumes/Backup/report.pdf".to_string();
        let paths = [on_disk.clone()];

        let plugged = availability.check_with(&paths, || t0, TEST_WAIT, |_| true, |_| true);
        assert_eq!(plugged[&on_disk], Presence::Present);

        let later = t0 + Duration::from_secs(5);
        let unplugged = availability.check_with(&paths, || later, TEST_WAIT, |_| false, |_| false);
        assert_eq!(unplugged[&on_disk], Presence::Unreachable);

        let deleted = availability.check_with(&paths, || later, TEST_WAIT, |_| true, |_| false);
        assert_eq!(deleted[&on_disk], Presence::Missing);
    }

    #[test]
    fn a_share_that_hung_during_the_lookup_still_gets_its_full_backoff() {
        let availability = Availability::default();
        let t0 = Instant::now();
        let paths = [r"\\nas\share\report.pdf".to_string()];
        availability.check_with(&paths, || t0, TEST_WAIT, |_| true, |_| true);

        let time = Cell::new(t0);
        let (release, held) = mpsc::channel::<()>();
        let held = Arc::new(Mutex::new(held));
        let hang = move |_: &str| {
            let _ = held.lock().expect("held probe").recv();
            true
        };
        let hung = availability.check_with(&paths, || time.get(), Duration::from_millis(20), hang, |_| {
            time.set(t0 + Duration::from_secs(40));
            false
        });
        drop(release);
        assert_eq!(hung[&paths[0]], Presence::Unreachable);

        let probes = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&probes);
        let probe = move |_: &str| {
            count.fetch_add(1, Ordering::SeqCst);
            true
        };
        let soon = t0 + Duration::from_secs(45);
        let again = availability.check_with(&paths, || soon, TEST_WAIT, probe, |_| true);
        assert_eq!(again[&paths[0]], Presence::Unreachable);
        assert_eq!(probes.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn volume_cache_is_bounded_by_max_capacity() {
        let availability = Availability::default();
        let t0 = Instant::now();
        let roots: HashSet<String> = (0..(MAX_CACHED_VOLUMES + 6))
            .map(|index| format!(r"\\nas\share-{index:03}\"))
            .collect();
        let reachable = availability.reachable_roots_with(roots, t0, TEST_WAIT, |_| true);
        assert_eq!(reachable.len(), MAX_CACHED_VOLUMES + 6);
        let cached_len = availability.volumes.lock().expect("volumes lock").len();
        assert_eq!(cached_len, MAX_CACHED_VOLUMES);
    }
}
