fn parts(name: &str) -> Vec<String> {
    let cut = |letter: char| letter.is_whitespace() || "._-/()".contains(letter);
    name.split(cut).filter(|part| !part.is_empty()).map(str::to_lowercase).collect()
}

fn humped(name: &str) -> String {
    let letters: Vec<char> = name.chars().collect();
    let mut spaced = String::with_capacity(name.len() + 8);
    for (at, letter) in letters.iter().enumerate() {
        let before = at.checked_sub(1).map(|at| letters[at]);
        let after = letters.get(at + 1);
        let starts = letter.is_ascii_uppercase()
            && before.is_some_and(|before| {
                before.is_ascii_lowercase()
                    || before.is_ascii_digit()
                    || (before.is_ascii_uppercase() && after.is_some_and(char::is_ascii_lowercase))
            });
        if starts {
            spaced.push(' ');
        }
        spaced.push(*letter);
    }
    spaced
}

fn initials(words: &[String]) -> String {
    words.iter().filter_map(|word| word.chars().next()).collect()
}

fn in_order(needle: &str, haystack: &str) -> bool {
    if needle.is_empty() || needle.len() > haystack.len() {
        return false;
    }
    let mut left = haystack.chars();
    needle.chars().all(|wanted| left.any(|letter| letter == wanted))
}

#[derive(Clone, Debug, Default)]
pub struct Names {
    name: String,
    words: Vec<String>,
    word: String,
    camel: String,
    folder: String,
    others: Vec<String>,
    full: String,
    short: String,
}

impl Names {
    pub fn new(name: &str, folder: &str, others: &[String]) -> Self {
        let words = parts(name);
        Self {
            word: initials(&words),
            camel: initials(&parts(&humped(name))),
            name: name.to_lowercase(),
            words,
            folder: folder.to_lowercase(),
            others: others.iter().map(|other| other.to_lowercase()).collect(),
            full: String::new(),
            short: String::new(),
        }
    }

    pub fn spell(&mut self, full: &str, short: &str) {
        self.full = full.to_lowercase();
        self.short = short.to_lowercase();
    }

    pub fn score(&self, query: &str) -> u32 {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return 1;
        }
        let compact: String = query.chars().filter(|letter| !letter.is_whitespace()).collect();
        let long = compact.chars().count() >= 2;
        let acronyms = [&self.camel, &self.word];
        let spelled = !self.full.is_empty();
        let other = |test: fn(&str, &str) -> bool| self.others.iter().any(|one| test(one, &query));
        let ranks = [
            (500, self.name == query),
            (400, self.name.starts_with(&query)),
            (360, acronyms.iter().any(|one| **one == compact)),
            (340, other(|one, query| one == query)),
            (320, acronyms.iter().any(|one| one.starts_with(&compact))),
            (300, spelled && (self.short == compact || self.full == compact)),
            (280, self.words.iter().any(|word| word.starts_with(&query))),
            (260, spelled && (self.full.starts_with(&compact) || self.short.starts_with(&compact))),
            (240, other(|one, query| one.starts_with(query))),
            (200, self.name.contains(&query)),
            (180, spelled && long && (self.full.contains(&compact) || self.short.contains(&compact))),
            (160, long && acronyms.iter().any(|one| one.contains(&compact))),
            (140, long && in_order(&compact, &self.camel)),
            (130, long && other(|one, query| one.contains(query))),
            (120, !self.folder.is_empty() && self.folder.contains(&query)),
        ];
        ranks.iter().find(|(_, hit)| *hit).map_or(0, |(score, _)| *score)
    }
}
