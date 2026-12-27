//! Which language to translate into. A direction is [`AUTO`], or a source and a target such as
//! `en-zh`; the source can be `auto` too. [`AUTO`] alone turns Chinese into English and everything
//! else into Chinese; [`plan`] says how that works out for one text.

use std::collections::VecDeque;
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::task::Poll;

use fuyu_api::Failure;

use crate::translator::MAX_CHARS;

/// Find out both languages.
pub const AUTO: &str = "auto";
/// From Chinese into English.
pub const ZH_EN: &str = "zh-en";
/// Into Chinese.
pub const EN_ZH: &str = "en-zh";
/// The languages, `zht` being Traditional Chinese.
pub const LANGUAGES: [&str; 14] = ["zh", "zht", "en", "ja", "ko", "fr", "de", "es", "ru", "pt", "it", "vi", "th", "ar"];

const TOGETHER: usize = 3;

/// The source and the target of a direction, each `auto` or one of [`LANGUAGES`]; `None` when it is
/// not a direction.
pub fn languages_of(direction: &str) -> Option<(&str, &str)> {
    if direction == AUTO {
        return Some((AUTO, AUTO));
    }
    let (source, target) = direction.split_once('-')?;
    let known = (source == AUTO || LANGUAGES.contains(&source)) && LANGUAGES.contains(&target);
    known.then_some((source, target))
}

/// The direction itself, or [`AUTO`] when it is not one.
pub fn normalize(direction: &str) -> &str {
    if languages_of(direction).is_some() { direction } else { AUTO }
}

fn other_than(source: &str) -> &'static str {
    if matches!(source, "zh" | "zht") { "en" } else { "zh" }
}

/// Write a direction. A known source with the target `auto` gets a target that makes sense.
pub fn between(source: &str, target: &str) -> String {
    match (source, target) {
        (AUTO, AUTO) => AUTO.to_owned(),
        (source, AUTO) => format!("{source}-{}", other_than(source)),
        (source, target) => format!("{source}-{target}"),
    }
}

/// The direction after the user picked another source.
pub fn with_source(direction: &str, next: &str) -> String {
    let (source, target) = languages_of(direction).unwrap_or((AUTO, AUTO));
    if next == AUTO {
        return between(AUTO, target);
    }
    if target != AUTO && target != next {
        return between(next, target);
    }
    let swapped = source != AUTO && source != next;
    between(next, if swapped { source } else { other_than(next) })
}

/// The direction after the user picked another target.
pub fn with_target(direction: &str, next: &str) -> String {
    let (source, target) = languages_of(direction).unwrap_or((AUTO, AUTO));
    if next == AUTO {
        return AUTO.to_owned();
    }
    if source != next {
        return between(source, next);
    }
    let swapped = target != AUTO && target != next;
    between(if swapped { target } else { AUTO }, next)
}

/// The other way round; `None` when a side is `auto`.
pub fn swapped(direction: &str) -> Option<String> {
    let (source, target) = languages_of(direction)?;
    (source != AUTO && target != AUTO && source != target).then(|| between(target, source))
}

fn is_han(letter: char) -> bool {
    matches!(letter, '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}')
}

#[derive(Default)]
struct Letters {
    han: usize,
    other: usize,
    other_words: usize,
}

fn count(text: &str) -> Letters {
    let mut found = Letters::default();
    let mut in_word = false;
    for letter in text.chars() {
        let han = is_han(letter);
        let other = !han && letter.is_alphabetic();
        found.han += usize::from(han);
        found.other += usize::from(other);
        found.other_words += usize::from(other && !in_word);
        in_word = other;
    }
    found
}

/// What [`AUTO`] means for one line: [`ZH_EN`] when it is mostly Chinese, else [`EN_ZH`]. A Chinese
/// sentence may hold a few foreign words, and a foreign one a few Chinese characters.
pub fn of_line(text: &str) -> &'static str {
    let Letters { han, other, other_words } = count(text);
    let few_words = other_words > 0 && other_words <= 2 && han >= other_words * 3;
    if han > 0 && (han * 2 >= other || few_words) { ZH_EN } else { EN_ZH }
}

/// Lines next to each other that go the same way.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Run {
    /// The lines.
    pub text: String,
    /// The line end that follows.
    pub after: &'static str,
    /// [`ZH_EN`] or [`EN_ZH`].
    pub direction: &'static str,
}

impl Run {
    pub const fn new(text: String, after: &'static str, direction: &'static str) -> Self {
        Self { text, after, direction }
    }
}

/// What [`AUTO`] means for a text.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Plan {
    /// All of it goes one way.
    Whole(&'static str),
    /// Chinese and foreign lines go their own way.
    Split(Vec<Run>),
    Unknown,
}

fn lines_with_ends(text: &str) -> impl Iterator<Item = (&str, &'static str)> {
    text.split_inclusive('\n').chain((text.is_empty() || text.ends_with('\n')).then_some("")).map(|line| {
        let ends = ["\r\n", "\n"].into_iter().find_map(|end| line.strip_suffix(end).map(|line| (line, end)));
        ends.unwrap_or((line, ""))
    })
}

/// Work out [`AUTO`] for a text.
pub fn plan(text: &str) -> Plan {
    let lines: Vec<_> = lines_with_ends(text)
        .map(|(line, after)| {
            let found = count(line);
            (line, after, (found.han + found.other > 0).then(|| of_line(line)))
        })
        .collect();
    let any = |wanted| lines.iter().any(|(_, _, direction)| *direction == Some(wanted));
    if !any(ZH_EN) {
        return Plan::Whole(EN_ZH);
    }
    if !any(EN_ZH) {
        return Plan::Whole(ZH_EN);
    }
    let all = count(text);
    if all.han * 4 < all.other {
        return Plan::Whole(EN_ZH);
    }
    let first = lines.iter().find_map(|(_, _, direction)| *direction).unwrap_or(EN_ZH);
    let mut runs: Vec<Run> = Vec::new();
    for (line, after, direction) in lines {
        let direction = direction.unwrap_or_else(|| runs.last().map_or(first, |last| last.direction));
        match runs.last_mut().filter(|last| last.direction == direction) {
            Some(last) => {
                last.text.push_str(last.after);
                last.text.push_str(line);
                last.after = after;
            }
            None => runs.push(Run { text: line.to_owned(), after, direction }),
        }
    }
    Plan::Split(runs)
}

fn apart(count: usize, translated: &str) -> Option<Vec<String>> {
    let lines = translated.lines().map(str::trim).filter(|line| !line.is_empty());
    let parts: Vec<String> = lines.map(str::to_owned).collect();
    (parts.len() == count).then_some(parts)
}

async fn together<F, T>(texts: &[&str], direction: &str, run: &mut F) -> Result<Vec<String>, Failure>
where
    F: FnMut(String, String) -> T,
    T: Future<Output = Result<String, Failure>>,
{
    if texts.len() > 1 && !texts.iter().any(|text| text.contains(['\r', '\n'])) {
        let answer = run(texts.join("\n"), direction.to_owned()).await?;
        if let Some(parts) = apart(texts.len(), &answer) {
            return Ok(parts);
        }
    }
    let mut answers = Vec::with_capacity(texts.len());
    for text in texts {
        answers.push(run((*text).to_owned(), direction.to_owned()).await?);
    }
    Ok(answers)
}

async fn each_way<F, T>(runs: Vec<Run>, mut run: F) -> Result<String, Failure>
where
    F: FnMut(String, String) -> T,
    T: Future<Output = Result<String, Failure>>,
{
    let mut answers = vec![String::new(); runs.len()];
    for direction in [ZH_EN, EN_ZH] {
        let (places, texts): (Vec<usize>, Vec<&str>) = runs
            .iter()
            .enumerate()
            .filter(|(_, one)| one.direction == direction)
            .map(|(place, one)| (place, one.text.trim_end()))
            .unzip();
        for (place, answer) in places.into_iter().zip(together(&texts, direction, &mut run).await?) {
            answers[place] = answer;
        }
    }
    let mut whole = String::new();
    for (one, answer) in runs.iter().zip(answers) {
        whole.push_str(answer.trim_end());
        whole.push_str(&one.text[one.text.trim_end().len()..]);
        whole.push_str(one.after);
    }
    Ok(whole)
}

/// Translate a text with `run(text, direction)`, which never gets [`AUTO`]: a text that mixes
/// Chinese with other languages goes out once per way, and comes back with its lines and blank
/// lines where they were.
pub async fn translate<F, T>(text: &str, direction: &str, mut run: F) -> Result<String, Failure>
where
    F: FnMut(String, String) -> T,
    T: Future<Output = Result<String, Failure>>,
{
    if direction != AUTO {
        return run(text.to_owned(), direction.to_owned()).await;
    }
    match plan(text) {
        Plan::Whole(direction) => run(text.to_owned(), direction.to_owned()).await,
        Plan::Split(runs) => each_way(runs, run).await,
        Plan::Unknown => run(text.to_owned(), AUTO.to_owned()).await,
    }
}

/// Like [`translate`], for an engine that tells the language itself: it gets [`AUTO`] unless the
/// text has to be split, and then only the Chinese lines are named as such.
pub async fn translate_keeping_auto<F, T>(text: &str, direction: &str, mut run: F) -> Result<String, Failure>
where
    F: FnMut(String, String) -> T,
    T: Future<Output = Result<String, Failure>>,
{
    match plan(text) {
        Plan::Split(runs) if direction == AUTO => {
            each_way(runs, |text, direction| run(text, if direction == ZH_EN { direction } else { AUTO.to_owned() })).await
        }
        _ => run(text.to_owned(), direction.to_owned()).await,
    }
}

/// Translated blocks of a page.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Blocks {
    /// One for each block given; absent when its request failed.
    pub texts: Vec<Option<String>>,
    /// The first thing that went wrong.
    pub failure: Option<Failure>,
}

impl Blocks {
    pub fn new(texts: Vec<Option<String>>) -> Self {
        Self { texts, failure: None }
    }
}

fuyu_api::setters!(Blocks { with_failure => failure: Option<Failure> });

enum Job {
    Several(Vec<usize>),
    Part(usize, usize),
}

fn breaks(letter: char) -> bool {
    letter.is_whitespace() || "，。！？；,.!?;".contains(letter)
}

fn parts_of(text: &str) -> Vec<String> {
    let letters: Vec<char> = text.chars().collect();
    let mut parts = Vec::new();
    let mut rest = letters.as_slice();
    while rest.len() > MAX_CHARS {
        let end = (MAX_CHARS / 2 + 1..=MAX_CHARS).rev().find(|end| breaks(rest[end - 1])).unwrap_or(MAX_CHARS);
        parts.push(rest[..end].iter().collect::<String>());
        rest = &rest[end..];
    }
    parts.push(rest.iter().collect());
    parts.iter().map(|part| part.trim().to_owned()).filter(|part| !part.is_empty()).collect()
}

fn batches(texts: &[String], directions: &[String]) -> Vec<Vec<usize>> {
    let mut batches: Vec<(Vec<usize>, usize)> = Vec::new();
    let mut ways: Vec<&String> = Vec::new();
    for direction in directions {
        if !ways.contains(&direction) {
            ways.push(direction);
        }
    }
    for way in ways {
        let from = batches.len();
        for (place, text) in texts.iter().enumerate().filter(|(place, _)| directions[*place] == *way) {
            let size = text.chars().count() + 1;
            match batches[from..].last_mut().filter(|(_, length)| length + size <= MAX_CHARS) {
                Some((batch, length)) => {
                    batch.push(place);
                    *length += size;
                }
                None => batches.push((vec![place], size)),
            }
        }
    }
    batches.into_iter().map(|(batch, _)| batch).collect()
}

/// Translate many short blocks, such as the lines read from a picture, in as few requests as fit and
/// at most three at a time. A request that fails leaves out only its own blocks; it is a failure
/// when nothing at all came back. Dropping the future sends nothing more.
pub async fn translate_blocks<F, T>(texts: &[String], direction: &str, mut run: F) -> Result<Blocks, Failure>
where
    F: FnMut(String, String) -> T,
    T: Future<Output = Result<String, Failure>>,
{
    let way = |text: &String| if direction == AUTO { of_line(text) } else { direction };
    let directions: Vec<String> = texts.iter().map(|text| way(text).to_owned()).collect();
    let parts: Vec<Vec<String>> = texts.iter().map(|text| parts_of(text)).collect();
    let mut done: Vec<Vec<Option<String>>> = parts.iter().map(|parts| vec![None; parts.len()]).collect();
    let mut answers: Vec<Option<String>> = vec![None; texts.len()];
    let mut failure = None;
    let one_by_one = |place: usize| (0..parts[place].len()).map(move |part| Job::Part(place, part));
    let mut waiting: VecDeque<Job> = VecDeque::new();
    for batch in batches(texts, &directions) {
        match batch.as_slice() {
            [place] => waiting.extend(one_by_one(*place)),
            _ => waiting.push_back(Job::Several(batch)),
        }
    }
    let mut running: Vec<(Job, Pin<Box<T>>)> = Vec::new();
    loop {
        while running.len() < TOGETHER
            && let Some(job) = waiting.pop_front()
        {
            let (text, place) = match &job {
                Job::Several(batch) => (batch.iter().map(|place| texts[*place].as_str()).collect::<Vec<_>>().join("\n"), batch[0]),
                Job::Part(place, part) => (parts[*place][*part].clone(), *place),
            };
            running.push((job, Box::pin(run(text, directions[place].clone()))));
        }
        if running.is_empty() {
            break;
        }
        let (job, answer) = poll_fn(|context| {
            for at in 0..running.len() {
                if let Poll::Ready(answer) = running[at].1.as_mut().poll(context) {
                    return Poll::Ready((running.remove(at).0, answer));
                }
            }
            Poll::Pending
        })
        .await;
        match (job, answer) {
            (_, Err(why)) => drop(failure.get_or_insert(why)),
            (Job::Part(place, part), Ok(text)) => done[place][part] = Some(text),
            (Job::Several(batch), Ok(text)) => match apart(batch.len(), &text) {
                Some(lines) => batch.into_iter().zip(lines).for_each(|(place, line)| answers[place] = Some(line)),
                None => waiting.extend(batch.into_iter().flat_map(one_by_one)),
            },
        }
    }
    for (place, parts) in done.into_iter().enumerate() {
        if answers[place].is_none() && !parts.is_empty() {
            let target = directions[place].split_once('-').map_or("", |(_, target)| target);
            let between = if target.starts_with("zh") || target == "ja" { "" } else { " " };
            let parts: Option<Vec<String>> = parts.into_iter().map(|part| part.as_deref().map(one_line)).collect();
            answers[place] = parts.map(|parts| parts.join(between));
        }
    }
    match failure {
        Some(why) if answers.iter().all(Option::is_none) => Err(why),
        failure => Ok(Blocks { texts: answers, failure }),
    }
}

fn one_line(text: &str) -> String {
    text.lines().map(str::trim).filter(|line| !line.is_empty()).collect::<Vec<_>>().join(" ")
}
