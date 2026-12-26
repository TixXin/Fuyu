use app_system_base::{Error, Result};

const LONGEST: usize = 256;

pub(super) struct Pattern {
    parts: Vec<Vec<char>>,
    anywhere: bool,
}

fn folded(text: &str) -> Vec<char> {
    #[cfg(target_os = "macos")]
    {
        app_system_base::files::fold_name(text).chars().collect()
    }
    #[cfg(windows)]
    {
        text.chars().flat_map(char::to_lowercase).collect()
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        text.chars().collect()
    }
}

impl Pattern {
    pub fn new(written: &str) -> Result<Self> {
        if written.is_empty() || written.len() > LONGEST {
            return Err(Error::invalid(format!(
                "a pattern is 1 to {LONGEST} bytes long"
            )));
        }
        let mut parts: Vec<Vec<char>> = written
            .split('/')
            .filter(|part| !part.is_empty())
            .map(folded)
            .collect();
        parts.dedup_by(|one, other| is_any_depth(one) && is_any_depth(other));
        Ok(Self {
            parts,
            anywhere: !written.contains('/'),
        })
    }

    pub fn fits(&self, path: &str) -> bool {
        let names: Vec<Vec<char>> = path.split('/').map(folded).collect();
        if self.anywhere {
            let Some(name) = names.last() else {
                return false;
            };
            return self.parts.first().is_some_and(|part| one_name(part, name));
        }
        let mut reached = vec![false; names.len() + 1];
        reached[0] = true;
        for part in &self.parts {
            if is_any_depth(part) {
                let first = reached.iter().position(|one| *one);
                if let Some(first) = first {
                    reached[first..].fill(true);
                }
                continue;
            }
            for at in (0..names.len()).rev() {
                reached[at + 1] = reached[at] && one_name(part, &names[at]);
            }
            reached[0] = false;
        }
        reached[names.len()]
    }
}

fn is_any_depth(part: &[char]) -> bool {
    part == ['*', '*']
}

fn one_name(pattern: &[char], name: &[char]) -> bool {
    let (mut at, mut seen) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while seen < name.len() {
        match pattern.get(at) {
            Some('*') => {
                star = Some((at, seen));
                at += 1;
            }
            Some(&wanted) if wanted == '?' || wanted == name[seen] => {
                at += 1;
                seen += 1;
            }
            _ => {
                let Some((from, taken)) = star else {
                    return false;
                };
                star = Some((from, taken + 1));
                at = from + 1;
                seen = taken + 1;
            }
        }
    }
    pattern[at..].iter().all(|left| *left == '*')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fits(pattern: &str, path: &str) -> bool {
        Pattern::new(pattern).expect("a pattern").fits(path)
    }

    #[test]
    fn a_pattern_without_a_slash_is_matched_against_the_name() {
        assert!(fits("*.jsonl", "a/b/session.jsonl"));
        assert!(fits("rollout-*.json?", "rollout-1.jsonl"));
        assert!(fits("node_modules", "x/node_modules"));
        assert!(!fits("*.jsonl", "a.jsonl/readme.md"));
        assert!(fits("*a*a*", "banana"));
        assert!(!fits("a?c", "ac"));
    }

    #[test]
    fn a_pattern_with_a_slash_is_matched_against_the_path() {
        assert!(fits("projects/*/*.jsonl", "projects/x/a.jsonl"));
        assert!(!fits("projects/*/*.jsonl", "projects/x/y/a.jsonl"));
        assert!(fits("projects/**/*.jsonl", "projects/a.jsonl"));
        assert!(fits("projects/**/*.jsonl", "projects/x/y/a.jsonl"));
        assert!(fits("**/target", "target"));
        assert!(fits("**/**/target/**", "a/target/b/c"));
        assert!(!fits("**/target", "target/debug"));
        assert!(fits("/a/b", "a/b"));
    }

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn case_does_not_matter_where_it_does_not_for_files() {
        assert!(fits("*.MD", "readme.md"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn unicode_normalization_does_not_matter_on_macos() {
        assert!(fits("Caf\u{00e9}.md", "CAFE\u{0301}.MD"));
        assert!(fits("*e\u{0301}.md", "caf\u{00e9}.md"));
    }
}
