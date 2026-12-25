use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use fuyu_contracts_media::lyrics::Line;
use fuyu_plugin::api::Caller;
use fuyu_system_base::timer::{Timer, Wait};
use fuyu_system_data::text::{MAX_TEXTS, Texts};

use crate::matching::{is_han, is_traditional, named_in_simplified, same_track, track_rank};
use crate::sources::lock;
use crate::uses::Text;
use crate::wait::within;

pub const PATIENCE_MS: u64 = 1_000;

const MANY_BYTES: usize = 128 * 1024;

type Track<'a> = (&'a str, &'a str, i64);

#[derive(Default)]
struct Memory {
    known: BTreeMap<String, Option<String>>,
    is_mute: bool,
}

#[derive(Default)]
pub struct Names(Mutex<Memory>);

impl Names {
    pub fn of(&self, text: &str) -> String {
        if !text.chars().any(is_han) {
            return text.to_owned();
        }
        let mut memory = lock(&self.0);
        match memory.known.get(text) {
            Some(answer) => answer.as_deref().unwrap_or(text).to_owned(),
            None => {
                memory.known.insert(text.to_owned(), None);
                text.to_owned()
            }
        }
    }

    fn both(&self, playing: &str, found: &str) -> (String, String) {
        if playing == found || !playing.chars().any(is_han) || !found.chars().any(is_han) {
            return (playing.to_owned(), found.to_owned());
        }
        (self.of(playing), self.of(found))
    }

    pub fn rank(&self, playing: Track<'_>, found: Track<'_>, by_title: bool) -> Option<(u8, bool, i64)> {
        let (title, other) = self.both(playing.0, found.0);
        let (artist, singer) = self.both(playing.1, found.1);
        track_rank((&title, &artist, playing.2), (&other, &singer, found.2), by_title)
    }

    pub fn is_same(&self, playing: Track<'_>, found: Track<'_>) -> bool {
        let (title, other) = self.both(playing.0, found.0);
        let (artist, singer) = self.both(playing.1, found.1);
        same_track((&title, &artist, playing.2), (&other, &singer, found.2))
    }

    fn wanted(&self) -> Vec<String> {
        let memory = lock(&self.0);
        if memory.is_mute {
            return Vec::new();
        }
        memory.known.iter().filter(|(_, answer)| answer.is_none()).map(|(text, _)| text.clone()).collect()
    }

    fn learn(&self, asked: Vec<String>, answers: Vec<String>) -> bool {
        let mut memory = lock(&self.0);
        let mut changed = false;
        for (text, answer) in asked.into_iter().zip(answers) {
            let answer = if answer.chars().count() == text.chars().count() { answer } else { text.clone() };
            changed |= answer != text;
            memory.known.insert(text, Some(answer));
        }
        changed
    }
}

pub struct Simple {
    text: Arc<dyn Text>,
    timer: Arc<dyn Timer>,
    names: Names,
}

fn is_kana(letter: char) -> bool {
    matches!(letter, '\u{3041}'..='\u{309f}' | '\u{30a1}'..='\u{30fa}' | '\u{ff66}'..='\u{ff9d}')
}

fn is_japanese(lines: &[Line]) -> bool {
    let with_kana = lines.iter().filter(|line| line.text.chars().any(is_kana)).count();
    let written = lines.iter().filter(|line| line.text.chars().any(|letter| is_kana(letter) || is_han(letter))).count();
    with_kana * 2 > written
}

fn simplify_words(line: &mut Line, names: &Names) {
    line.text = names.of(&line.text);
    let sung: String = line.words.iter().map(|word| word.text.as_str()).collect();
    let sung = names.of(&sung);
    let mut letters = sung.chars();
    for word in &mut line.words {
        word.text = letters.by_ref().take(word.text.chars().count()).collect();
    }
}

impl Simple {
    pub fn new(text: Arc<dyn Text>, timer: Arc<dyn Timer>) -> Self {
        Self { text, timer, names: Names::default() }
    }

    pub async fn rest(&self, bytes: usize) {
        if bytes >= MANY_BYTES
            && let Err(failure) = self.timer.wait(Caller::default(), Wait { millis: 0 }).await
        {
            eprintln!("could not wait for the next turn: {}", failure.code);
        }
    }

    pub async fn settled<T>(&self, judge: impl Fn(&Names) -> T) -> T {
        let mut judged = judge(&self.names);
        while self.ask().await {
            judged = judge(&self.names);
        }
        judged
    }

    async fn ask(&self) -> bool {
        let asked = self.names.wanted();
        let mut answers = Vec::with_capacity(asked.len());
        for texts in asked.chunks(MAX_TEXTS) {
            let work = self.text.simplify(Caller::default(), Texts { texts: texts.to_vec() });
            match within(&*self.timer, PATIENCE_MS, work).await {
                Some(Ok(some)) if some.len() == texts.len() => answers.extend(some),
                _ => {
                    eprintln!("the text could not be turned into simplified Chinese");
                    lock(&self.names.0).is_mute = true;
                    return false;
                }
            }
        }
        self.names.learn(asked, answers)
    }

    pub async fn show(&self, lines: &mut Vec<Line>, title: &str, artist: &str) {
        if !named_in_simplified(title, artist) {
            return;
        }
        let text: String = lines.iter().map(|line| line.text.as_str()).collect();
        let translation: String = lines.iter().map(|line| line.translation.as_str()).collect();
        let words = is_traditional(&text) && !is_japanese(lines);
        if !words && !is_traditional(&translation) {
            return;
        }
        let shown = |names: &Names| {
            let mut lines = lines.clone();
            for line in &mut lines {
                if words {
                    simplify_words(line, names);
                }
                line.translation = names.of(&line.translation);
            }
            lines
        };
        *lines = self.settled(shown).await;
    }
}
