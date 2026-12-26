mod parse;
mod vm;

pub use vm::TooSlow;

const BASE_STEPS: u64 = 2_000_000;
const STEPS_PER_UNIT: u64 = 40;
const MOST_STEPS: u64 = 12_000_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    Pattern(String),
    TooSlow,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Set {
    Digit,
    Word,
    Space,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Class {
    pub negate: bool,
    pub ranges: Vec<(u16, u16)>,
    pub sets: Vec<(Set, bool)>,
}

#[derive(Debug, Clone)]
pub(crate) enum Inst {
    Unit(u16),
    Any,
    Class(Box<Class>),
    Start,
    End,
    Boundary(bool),
    Save(usize),
    Reset(usize, usize),
    Split(isize, isize),
    Jump(isize),
    Mark(usize),
    Progress(usize),
    Back(usize),
    Look { behind: bool, negate: bool, program: Vec<Inst> },
    Ends,
    Match,
}

#[derive(Debug, Clone)]
pub struct Regex {
    program: Vec<Inst>,
    groups: usize,
    slots: usize,
    ignore_case: bool,
}

pub type Captures = Vec<Option<(usize, usize)>>;

pub fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn lossy(units: &[u16]) -> String {
    String::from_utf16_lossy(units)
}

impl Regex {
    pub fn new(pattern: &str, ignore_case: bool) -> Result<Self, Fault> {
        let parsed = parse::parse(&units(pattern)).map_err(Fault::Pattern)?;
        Ok(Self { program: parsed.program, groups: parsed.groups, slots: parsed.slots, ignore_case })
    }

    pub fn groups(&self) -> usize {
        self.groups
    }

    fn budget(length: usize) -> u64 {
        (BASE_STEPS + STEPS_PER_UNIT * length as u64).min(MOST_STEPS)
    }

    fn find(&self, text: &[u16], from: usize, budget: &mut u64) -> Result<Option<Captures>, TooSlow> {
        let anchored = matches!(self.program.get(1), Some(Inst::Start));
        let first = match self.program.get(1) {
            Some(Inst::Unit(unit)) if !self.ignore_case => Some(*unit),
            _ => None,
        };
        let machine = vm::Machine { text, ignore_case: self.ignore_case };
        for at in from..=text.len() {
            if anchored && at > 0 {
                break;
            }
            if first.is_some_and(|unit| text.get(at) != Some(&unit)) {
                *budget = budget.checked_sub(1).ok_or(TooSlow)?;
                continue;
            }
            let mut slots = vec![None; self.slots];
            if machine.run(&self.program, at, &mut slots, budget)?.is_some() {
                let captures = (0..=self.groups).map(|group| slots[2 * group].zip(slots[2 * group + 1])).collect();
                return Ok(Some(captures));
            }
        }
        Ok(None)
    }

    pub fn test(&self, text: &str) -> Result<bool, Fault> {
        let text = units(text);
        let mut budget = Self::budget(text.len());
        Ok(self.find(&text, 0, &mut budget).map_err(|TooSlow| Fault::TooSlow)?.is_some())
    }

    pub fn group(&self, text: &str, group: usize) -> Result<Option<String>, Fault> {
        let text = units(text);
        let mut budget = Self::budget(text.len());
        let found = self.find(&text, 0, &mut budget).map_err(|TooSlow| Fault::TooSlow)?;
        Ok(found.map(|captures| captures.get(group).copied().flatten().map_or_else(String::new, |(from, to)| lossy(&text[from..to]))))
    }

    pub fn replace_all(&self, text: &str, replacement: &str, limit: usize) -> Result<Option<String>, Fault> {
        let text = units(text);
        let replacement = units(replacement);
        let mut budget = Self::budget(text.len());
        let mut out: Vec<u16> = Vec::new();
        let (mut copied, mut from) = (0, 0);
        while from <= text.len() {
            let Some(found) = self.find(&text, from, &mut budget).map_err(|TooSlow| Fault::TooSlow)? else { break };
            let Some((start, end)) = found[0] else { break };
            out.extend_from_slice(&text[copied..start]);
            expand(&mut out, &replacement, &text, &found, (start, end));
            if out.len() > limit {
                return Ok(None);
            }
            copied = end;
            from = if end == start { end + 1 } else { end };
        }
        out.extend_from_slice(&text[copied.min(text.len())..]);
        Ok((out.len() <= limit).then(|| lossy(&out)))
    }
}

fn digit(unit: u16) -> Option<usize> {
    (0x30..=0x39).contains(&unit).then(|| usize::from(unit - 0x30))
}

fn expand(out: &mut Vec<u16>, replacement: &[u16], text: &[u16], captures: &Captures, matched: (usize, usize)) {
    let group = |out: &mut Vec<u16>, number: usize| {
        if let Some((from, to)) = captures[number] {
            out.extend_from_slice(&text[from..to]);
        }
    };
    let groups = captures.len() - 1;
    let mut at = 0;
    while at < replacement.len() {
        let unit = replacement[at];
        let next = replacement.get(at + 1).copied();
        if unit != u16::from(b'$') || next.is_none() {
            out.push(unit);
            at += 1;
            continue;
        }
        let next = next.unwrap_or_default();
        match u8::try_from(next).unwrap_or(0) {
            b'$' => out.push(u16::from(b'$')),
            b'&' => out.extend_from_slice(&text[matched.0..matched.1]),
            b'`' => out.extend_from_slice(&text[..matched.0]),
            b'\'' => out.extend_from_slice(&text[matched.1..]),
            _ => {
                let one = digit(next);
                let two = one.zip(replacement.get(at + 2).copied().and_then(digit)).map(|(a, b)| a * 10 + b);
                if let Some(number) = two.filter(|number| (1..=groups).contains(number)) {
                    group(out, number);
                    at += 3;
                    continue;
                }
                match one.filter(|number| (1..=groups).contains(number)) {
                    Some(number) => group(out, number),
                    None => {
                        out.push(unit);
                        at += 1;
                        continue;
                    }
                }
            }
        }
        at += 2;
    }
}
