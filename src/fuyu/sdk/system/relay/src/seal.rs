use sha2::{Digest, Sha256};

use crate::{Reply, Respond, Shown};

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
        sealed([crate::SERVICE, &self.id, &self.digest, kind, words])
    }
}

impl Shown {
    /// What a button carries that lets the plugin holding this request answer it, drawn by the
    /// plugin that one is part of. See [`crate::Relay::by_press`].
    pub fn seal(&self) -> String {
        sealed([crate::SERVICE, &self.id, &self.digest, "by-press", ""])
    }
}

fn sealed(parts: [&str; 5]) -> String {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update((part.len() as u64).to_le_bytes());
        hasher.update(part.as_bytes());
    }
    hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect()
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
        let passed_on = Shown::new("1".into(), "d".into()).seal();
        assert!(!seals.contains(&passed_on));
        assert_ne!(passed_on, Shown::new("1".into(), "e".into()).seal());
    }
}
