use std::time::{Duration, Instant};

const MOST: usize = 8;
const KEPT_FOR: Duration = Duration::from_secs(10 * 60);

pub(crate) struct WaitingNotices<T> {
    items: Vec<(String, Instant, T)>,
}

impl<T> WaitingNotices<T> {
    pub(crate) const fn new() -> Self {
        Self { items: Vec::new() }
    }

    pub(crate) fn keep(&mut self, tag: &str, notice: T, now: Instant) {
        self.take(tag);
        if self.items.len() >= MOST {
            self.items.remove(0);
        }
        self.items.push((tag.to_owned(), now, notice));
    }

    pub(crate) fn take(&mut self, tag: &str) -> Option<T> {
        let at = self.items.iter().position(|(kept, ..)| kept == tag)?;
        Some(self.items.remove(at).2)
    }

    pub(crate) fn take_fresh(&mut self, now: Instant) -> Vec<T> {
        std::mem::take(&mut self.items).into_iter().filter(|(_, since, _)| now.saturating_duration_since(*since) < KEPT_FOR).map(|(.., notice)| notice).collect()
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{WaitingNotices, KEPT_FOR, MOST};

    #[test]
    fn each_notice_is_handed_out_once_whoever_asks_first() {
        let (mut waiting, now) = (WaitingNotices::new(), Instant::now());
        waiting.keep("a", 1, now);
        waiting.keep("b", 2, now);
        waiting.keep("a", 3, now);
        assert_eq!(waiting.take("b"), Some(2));
        assert_eq!(waiting.take("b"), None);
        assert_eq!(waiting.take_fresh(now), [3]);
        assert!(waiting.take_fresh(now).is_empty());
    }

    #[test]
    fn old_notices_and_the_oldest_of_too_many_are_dropped() {
        let (mut waiting, start) = (WaitingNotices::new(), Instant::now());
        waiting.keep("old", 0, start);
        let later = start + KEPT_FOR + Duration::from_secs(1);
        for index in 1..=MOST {
            waiting.keep(&index.to_string(), index, later);
        }
        assert_eq!(waiting.take("old"), None);
        waiting.keep("stale", 99, start);
        let fresh = waiting.take_fresh(later);
        assert_eq!(fresh, (2..=MOST).collect::<Vec<_>>());
    }
}
