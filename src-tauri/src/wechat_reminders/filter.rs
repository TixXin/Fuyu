#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ContactFilter {
    contacts: Vec<String>,
    lowered: Vec<String>,
    allow_mentions: bool,
}

impl Default for ContactFilter {
    fn default() -> Self {
        Self {
            contacts: Vec::new(),
            lowered: Vec::new(),
            allow_mentions: true,
        }
    }
}

impl ContactFilter {
    pub(super) fn new(raw_contacts: Vec<String>, allow_mentions: bool) -> Self {
        let mut contacts = Vec::new();
        let mut lowered = Vec::new();
        for entry in raw_contacts {
            let trimmed = entry.trim();
            if trimmed.is_empty() {
                continue;
            }
            let key = trimmed.to_lowercase();
            if !lowered.contains(&key) {
                contacts.push(trimmed.to_string());
                lowered.push(key);
            }
        }
        Self {
            contacts,
            lowered,
            allow_mentions,
        }
    }

    pub(super) fn is_active(&self) -> bool {
        !self.lowered.is_empty()
    }

    pub(super) fn contacts(&self) -> &[String] {
        &self.contacts
    }

    pub(super) fn allow_mentions(&self) -> bool {
        self.allow_mentions
    }

    pub(super) fn allows_plain(&self) -> bool {
        !self.is_active()
    }

    pub(super) fn matches_session(&self, contact: &str, mentioned: bool) -> bool {
        if !self.is_active() {
            return true;
        }
        if self.allow_mentions && mentioned {
            return true;
        }
        let target = contact.trim().to_lowercase();
        if target.is_empty() {
            return false;
        }
        self.lowered.iter().any(|needle| target.contains(needle))
    }
}

#[cfg(test)]
mod tests {
    use super::ContactFilter;

    #[test]
    fn empty_whitelist_allows_all_sessions_and_plain_flashes() {
        let filter = ContactFilter::default();
        assert!(!filter.is_active());
        assert!(filter.allows_plain());
        assert!(filter.matches_session("张三", false));
        assert!(filter.matches_session("", false));
    }

    #[test]
    fn active_whitelist_matches_contact_substrings_case_insensitively_and_suppresses_plain() {
        let filter = ContactFilter::new(
            vec!["  研发群 ".into(), "Alice".into(), "alice".into(), "".into()],
            false,
        );
        assert!(filter.is_active());
        assert_eq!(filter.contacts(), &["研发群", "Alice"]);
        assert!(!filter.allows_plain());
        assert!(filter.matches_session("研发群(12)", false));
        assert!(filter.matches_session("alice wang", false));
        assert!(!filter.matches_session("产品交流群", false));
        assert!(!filter.matches_session("产品交流群", true));
        assert!(!filter.matches_session("   ", false));
    }

    #[test]
    fn group_mentions_bypass_whitelist_only_when_enabled() {
        let allow = ContactFilter::new(vec!["老板".into()], true);
        assert!(allow.matches_session("项目大群(88)", true));
        assert!(!allow.matches_session("项目大群(88)", false));
        assert!(!allow.allows_plain());

        let strict = ContactFilter::new(vec!["老板".into()], false);
        assert!(!strict.matches_session("项目大群(88)", true));
    }
}
