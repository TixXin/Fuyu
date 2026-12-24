use std::ops::Range;

use gpui::{HighlightStyle, Hsla};

use crate::theme::{Palette, over};

const MOST: usize = 200_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    Word,
    Text,
    Number,
    Note,
    Name,
}

impl Part {
    fn color(self, colors: &Palette) -> Hsla {
        match self {
            Self::Word => colors.accent,
            Self::Text => colors.good,
            Self::Number => colors.warn,
            Self::Note => over(colors.faint, colors.surface),
            Self::Name => colors.info,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    Code,
    Shell,
    Data,
    Tags,
}

struct Tongue {
    names: &'static [&'static str],
    shape: Shape,
    notes: &'static [&'static str],
    block: Option<(&'static str, &'static str)>,
    quotes: &'static str,
    words: &'static str,
}

const C_LIKE: &str = "abstract async await break case catch class const continue default delete do else enum export extends extern false final finally for from func function get goto if implements import in instanceof interface is let namespace new nil null of operator override package private protected public readonly return sealed set static struct super switch template this throw true try type typedef typeof undefined union using var virtual void volatile while with yield";
const RUST: &str = "as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut pub ref return self static struct super trait true type unsafe use where while";
const PYTHON: &str = "and as assert async await break class continue def del elif else except False finally for from global if import in is lambda None nonlocal not or pass raise return True try while with yield begin end do module require then unless until self";
const SHELL: &str = "case do done elif else esac export fi for function if in local return select set sudo then until while begin catch filter foreach param process throw try";
const SQL: &str = "add all alter and as asc between by case create cross default delete desc distinct drop else end exists from full group having if in index inner insert into is join key left like limit not null offset on or order outer primary references right select set table then union unique update values view when where with";
const DATA: &str = "true false null yes no on off";

const TONGUES: &[Tongue] = &[
    Tongue { names: &["rust", "rs"], shape: Shape::Code, notes: &["//"], block: Some(("/*", "*/")), quotes: "\"", words: RUST },
    Tongue { names: &["js", "javascript", "jsx", "ts", "typescript", "tsx", "mjs", "cjs", "java", "kotlin", "kt", "swift", "c", "h", "cpp", "c++", "cs", "csharp", "go", "php", "dart", "scala", "css", "scss", "less", "objc"], shape: Shape::Code, notes: &["//"], block: Some(("/*", "*/")), quotes: "\"'`", words: C_LIKE },
    Tongue { names: &["python", "py", "ruby", "rb", "r", "elixir"], shape: Shape::Code, notes: &["#"], block: None, quotes: "\"'", words: PYTHON },
    Tongue { names: &["sh", "bash", "zsh", "shell", "console", "fish", "powershell", "ps1", "pwsh", "cmd", "bat", "dockerfile", "makefile", "make"], shape: Shape::Shell, notes: &["#"], block: Some(("<#", "#>")), quotes: "\"'", words: SHELL },
    Tongue { names: &["json", "jsonc", "json5"], shape: Shape::Data, notes: &["//"], block: Some(("/*", "*/")), quotes: "\"", words: DATA },
    Tongue { names: &["yaml", "yml", "toml", "ini", "env", "properties"], shape: Shape::Data, notes: &["#", ";"], block: None, quotes: "\"'", words: DATA },
    Tongue { names: &["sql"], shape: Shape::Code, notes: &["--"], block: Some(("/*", "*/")), quotes: "'\"`", words: SQL },
    Tongue { names: &["lua", "haskell", "hs"], shape: Shape::Code, notes: &["--"], block: None, quotes: "\"'", words: "and break do else elseif end false for function if in local module nil not or repeat return then true type until where while" },
    Tongue { names: &["html", "xml", "svg", "vue", "xaml", "plist"], shape: Shape::Tags, notes: &[], block: Some(("<!--", "-->")), quotes: "\"'", words: "" },
];

fn tongue(name: &str) -> Option<&'static Tongue> {
    let name = name.trim().to_ascii_lowercase();
    TONGUES.iter().find(|tongue| tongue.names.contains(&name.as_str()))
}

fn in_word(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_'
}

fn quoted(rest: &str, quote: char) -> usize {
    let long: String = std::iter::repeat_n(quote, 3).collect();
    if quote != '`' && rest.starts_with(&long) {
        return rest[3..].find(&long).map_or(rest.len(), |at| at + 6);
    }
    let mut skip = false;
    for (at, letter) in rest.char_indices().skip(1) {
        match letter {
            _ if skip => skip = false,
            '\\' => skip = true,
            '\n' if quote != '`' => return at,
            _ if letter == quote => return at + letter.len_utf8(),
            _ => {}
        }
    }
    rest.len()
}

pub(crate) fn parts(source: &str, language: &str) -> Vec<(Range<usize>, Part)> {
    let Some(tongue) = tongue(language).filter(|_| source.len() <= MOST) else {
        return Vec::new();
    };
    let whole_word = |word: &str| tongue.words.split(' ').any(|known| known == word || (tongue.names[0] == "sql" && known.eq_ignore_ascii_case(word)));
    let mut found = Vec::new();
    let mut at = 0;
    let mut before = '\n';
    let mut fresh = true;
    while let Some(letter) = source[at..].chars().next() {
        let rest = &source[at..];
        let line_end = || rest.find('\n').unwrap_or(rest.len());
        let mut part = None;
        let mut long = letter.len_utf8();
        if let Some((open, close)) = tongue.block.filter(|(open, _)| rest.starts_with(open)) {
            long = rest[open.len()..].find(close).map_or(rest.len(), |end| end + open.len() + close.len());
            part = Some(Part::Note);
        } else if tongue.notes.iter().any(|note| rest.starts_with(note)) && (before.is_whitespace() || tongue.notes[0].len() > 1 && before != ':') {
            long = line_end();
            part = Some(Part::Note);
        } else if tongue.quotes.contains(letter) && (letter != '\'' || !in_word(before)) {
            long = quoted(rest, letter);
            let key = tongue.shape == Shape::Data && rest[long..].trim_start_matches(' ').starts_with([':', '=']);
            part = Some(if key { Part::Name } else { Part::Text });
        } else if letter.is_ascii_digit() && !in_word(before) {
            long = rest.find(|letter: char| !in_word(letter) && letter != '.').unwrap_or(rest.len());
            part = Some(Part::Number);
        } else if tongue.shape == Shape::Shell && (letter == '$' || (letter == '-' && before.is_whitespace())) {
            long = letter.len_utf8() + rest[1..].find(|letter: char| !in_word(letter) && letter != '-').unwrap_or(rest.len() - 1);
            part = (long > 1).then_some(Part::Number);
        } else if letter.is_alphabetic() || letter == '_' {
            let joined = |letter: char| in_word(letter) || (letter == '-' && tongue.shape != Shape::Code) || (tongue.shape == Shape::Shell && fresh && "./\\:".contains(letter));
            long = rest.find(|letter: char| !joined(letter)).unwrap_or(rest.len());
            let word = &rest[..long];
            let after = rest[long..].chars().next();
            let named = match tongue.shape {
                Shape::Code => after == Some('(') || (letter.is_uppercase() && tongue.names[0] != "sql"),
                Shape::Shell => fresh,
                Shape::Data => fresh && rest[long..].trim_start_matches(' ').starts_with([':', '=']),
                Shape::Tags => before == '<' || before == '/',
            };
            part = if whole_word(word) { Some(Part::Word) } else { named.then_some(Part::Name) };
        }
        if let Some(part) = part {
            found.push((at..at + long, part));
        }
        let last = source[at..at + long].chars().next_back().unwrap_or(letter);
        fresh = match last {
            '\n' | '|' | '&' | ';' | '(' => true,
            '-' if tongue.shape == Shape::Data => fresh,
            last if last.is_whitespace() => fresh,
            _ => part == Some(Part::Word) && tongue.shape == Shape::Shell,
        };
        before = last;
        at += long;
    }
    found
}

pub(crate) fn highlights(source: &str, language: &str, colors: &Palette) -> Vec<(Range<usize>, HighlightStyle)> {
    parts(source, language).into_iter().map(|(range, part)| (range, HighlightStyle { color: Some(part.color(colors)), ..HighlightStyle::default() })).collect()
}
