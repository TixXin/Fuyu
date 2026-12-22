const SETTLE_MS: i64 = 3 * 60_000;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnreadBadge {
    known: Option<u32>,
    away: bool,
    back_at: Option<i64>,
}

impl UnreadBadge {
    pub fn out_of_sight(&mut self) {
        self.away = true;
        self.back_at = None;
    }

    pub fn cleared(&mut self, now_ms: i64) {
        if self.away {
            self.back_at.get_or_insert(now_ms);
        } else {
            self.known = Some(0);
        }
    }

    pub fn grew_to(&mut self, unread: u32, now_ms: i64) -> bool {
        let stayed_clear = self.away && self.back_at.is_some_and(|at| now_ms.saturating_sub(at) >= SETTLE_MS);
        let before = if stayed_clear { Some(0) } else { self.known };
        *self = Self { known: Some(unread), away: false, back_at: None };
        before.is_some_and(|before| unread > before)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_count_is_only_a_baseline() {
        let mut badge = UnreadBadge::default();
        assert!(!badge.grew_to(5, 0));
        assert!(!badge.grew_to(5, 3_000));
        assert!(badge.grew_to(6, 6_000));
        assert!(!badge.grew_to(2, 9_000));
        assert!(badge.grew_to(3, 12_000));
    }

    #[test]
    fn a_message_after_an_empty_badge_is_news() {
        let mut badge = UnreadBadge::default();
        badge.cleared(0);
        assert!(badge.grew_to(1, 3_000));
        badge.cleared(6_000);
        assert!(badge.grew_to(1, 9_000));
    }

    #[test]
    fn unread_messages_that_come_back_with_the_app_are_not_news() {
        let mut badge = UnreadBadge::default();
        badge.grew_to(5, 0);
        badge.out_of_sight();
        assert!(!badge.grew_to(5, 60_000), "the Dock restarted");
        badge.out_of_sight();
        badge.cleared(120_000);
        assert!(!badge.grew_to(5, 130_000), "the app opened and then loaded its old count");
        badge.out_of_sight();
        badge.cleared(200_000);
        assert!(badge.grew_to(7, 210_000), "two more arrived while it was closed");
    }

    #[test]
    fn an_app_that_starts_after_fuyu_sets_the_baseline_first() {
        let mut badge = UnreadBadge::default();
        badge.out_of_sight();
        badge.cleared(1_000);
        assert!(!badge.grew_to(5, 9_000));
        assert!(badge.grew_to(6, 12_000));
    }

    #[test]
    fn old_messages_that_load_after_a_slow_login_are_not_news() {
        let mut reopened = UnreadBadge::default();
        reopened.grew_to(5, 0);
        reopened.out_of_sight();
        reopened.cleared(1_000);
        assert!(!reopened.grew_to(5, 2 * 60_000));

        let mut started_together = UnreadBadge::default();
        started_together.out_of_sight();
        started_together.cleared(1_000);
        assert!(!started_together.grew_to(5, 2 * 60_000));
    }

    #[test]
    fn the_first_message_three_minutes_after_an_empty_start_is_news() {
        let mut started_together = UnreadBadge::default();
        started_together.out_of_sight();
        started_together.cleared(1_000);
        assert!(started_together.grew_to(1, 1_000 + 3 * 60_000));
    }

    #[test]
    fn a_message_long_after_the_app_came_back_empty_is_news() {
        let mut badge = UnreadBadge::default();
        badge.grew_to(5, 0);
        badge.out_of_sight();
        badge.cleared(1_000);
        assert!(badge.grew_to(1, 1_000 + SETTLE_MS));
    }
}
