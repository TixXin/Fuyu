use sha2::{Digest, Sha256};

use crate::{Reply, Respond};

impl Respond {
    /// What a button that gives exactly this answer carries: `button(…).seals(respond.seal())`.
    /// One press lets one such answer through, once. Refusing and handing back need no seal.
    pub fn seal(&self) -> String {
        let (kind, words) = match &self.reply {
            Reply::HandBack => ("hand-back", ""),
            Reply::Silent => ("silent", ""),
            Reply::Allow => ("allow", ""),
            Reply::Deny(reason) => ("deny", reason.as_deref().unwrap_or_default()),
            Reply::Answer(answer) => ("answer", answer.as_str()),
        };
        let mut hasher = Sha256::new();
        for part in [crate::SERVICE, &self.id, &self.digest, kind, words] {
            hasher.update((part.len() as u64).to_le_bytes());
            hasher.update(part.as_bytes());
        }
        hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seal_stands_for_one_request_its_content_and_one_answer() {
        let one = |id: &str, digest: &str, reply| Respond { id: id.into(), digest: digest.into(), reply }.seal();
        let seals = [
            one("1", "d", Reply::Allow),
            one("2", "d", Reply::Allow),
            one("1", "e", Reply::Allow),
            one("1d", "", Reply::Allow),
            one("1", "d", Reply::Deny(None)),
            one("1", "d", Reply::Answer(String::new())),
            one("1", "d", Reply::Answer("y".into())),
        ];
        let different: std::collections::BTreeSet<_> = seals.iter().collect();
        assert_eq!(different.len(), seals.len());
        assert_eq!(seals[0], one("1", "d", Reply::Allow));
    }
}
