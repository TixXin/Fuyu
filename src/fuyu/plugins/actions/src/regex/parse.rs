use super::{Class, Inst, Set};

const MOST_INSTRUCTIONS: usize = 20_000;
const MOST_DEPTH: usize = 40;

pub(super) struct Parsed {
    pub program: Vec<Inst>,
    pub groups: usize,
    pub slots: usize,
}

struct Parser<'a> {
    source: &'a [u16],
    at: usize,
    groups: usize,
    total: usize,
    names: Vec<(Vec<u16>, usize)>,
    registers: usize,
    depth: usize,
}

type Out = Result<Vec<Inst>, String>;

fn is(unit: Option<u16>, letter: u8) -> bool {
    unit == Some(u16::from(letter))
}

fn scan(source: &[u16]) -> (usize, Vec<(Vec<u16>, usize)>) {
    let (mut at, mut total, mut names, mut in_class) = (0, 0, Vec::new(), false);
    while at < source.len() {
        let unit = source[at];
        if unit == u16::from(b'\\') {
            at += 2;
            continue;
        }
        if in_class {
            in_class = unit != u16::from(b']');
        } else if unit == u16::from(b'[') {
            in_class = true;
        } else if unit == u16::from(b'(') {
            let question = is(source.get(at + 1).copied(), b'?');
            let named = question && is(source.get(at + 2).copied(), b'<') && !is(source.get(at + 3).copied(), b'=') && !is(source.get(at + 3).copied(), b'!');
            if !question || named {
                total += 1;
            }
            if named {
                let name = source[at + 3..].iter().copied().take_while(|unit| *unit != u16::from(b'>')).collect();
                names.push((name, total));
            }
        }
        at += 1;
    }
    (total, names)
}

pub(super) fn parse(source: &[u16]) -> Result<Parsed, String> {
    let (total, names) = scan(source);
    let mut parser = Parser { source, at: 0, groups: 0, total, names, registers: 0, depth: 0 };
    let body = parser.disjunction()?;
    if parser.at < source.len() {
        return Err("an unmatched )".into());
    }
    let mut program = vec![Inst::Save(0)];
    program.extend(body);
    program.extend([Inst::Save(1), Inst::Match]);
    let slots = 2 * (total + 1) + parser.registers;
    relocate(&mut program, 2 * (total + 1));
    Ok(Parsed { program, groups: total, slots })
}

fn relocate(program: &mut [Inst], base: usize) {
    for inst in program {
        match inst {
            Inst::Mark(register) | Inst::Progress(register) => *register += base,
            Inst::Look { program, .. } => relocate(program, base),
            _ => {}
        }
    }
}

fn skip(length: usize) -> isize {
    isize::try_from(length).unwrap_or(isize::MAX)
}

fn hex(unit: u16) -> Option<u32> {
    char::from_u32(u32::from(unit))?.to_digit(16)
}

impl Parser<'_> {
    fn peek(&self) -> Option<u16> {
        self.source.get(self.at).copied()
    }

    fn eat(&mut self, letter: u8) -> bool {
        let found = is(self.peek(), letter);
        if found {
            self.at += 1;
        }
        found
    }

    fn disjunction(&mut self) -> Out {
        self.depth += 1;
        if self.depth > MOST_DEPTH {
            return Err("groups are nested too deeply".into());
        }
        let mut branches = vec![self.alternative()?];
        while self.eat(b'|') {
            branches.push(self.alternative()?);
        }
        self.depth -= 1;
        let mut joined = branches.pop().unwrap_or_default();
        while let Some(branch) = branches.pop() {
            let mut next = vec![Inst::Split(1, skip(branch.len() + 2))];
            next.extend(branch);
            next.push(Inst::Jump(skip(joined.len() + 1)));
            next.extend(joined);
            joined = next;
        }
        Ok(joined)
    }

    fn alternative(&mut self) -> Out {
        let mut program = Vec::new();
        while let Some(unit) = self.peek() {
            if unit == u16::from(b'|') || unit == u16::from(b')') {
                break;
            }
            let before = self.groups;
            let (atom, repeatable) = self.atom()?;
            let atom = if repeatable { self.quantified(atom, before)? } else { atom };
            program.extend(atom);
            if program.len() > MOST_INSTRUCTIONS {
                return Err("the pattern is too large".into());
            }
        }
        Ok(program)
    }

    fn number(&mut self) -> Option<usize> {
        let mut value: Option<usize> = None;
        while let Some(digit) = self.peek().and_then(|unit| (0x30..=0x39).contains(&unit).then(|| usize::from(unit - 0x30))) {
            value = Some(value.unwrap_or(0).saturating_mul(10).saturating_add(digit));
            self.at += 1;
        }
        value
    }

    fn braces(&mut self) -> Option<(usize, Option<usize>)> {
        let start = self.at;
        self.at += 1;
        let least = self.number();
        let most = if self.eat(b',') { self.number() } else { least };
        if let Some(least) = least
            && self.eat(b'}')
        {
            return Some((least, most));
        }
        self.at = start;
        None
    }

    fn quantified(&mut self, atom: Vec<Inst>, before: usize) -> Out {
        let symbol = match self.peek().and_then(|unit| u8::try_from(unit).ok()) {
            Some(b'*') => Some((0, None)),
            Some(b'+') => Some((1, None)),
            Some(b'?') => Some((0, Some(1))),
            _ => None,
        };
        let range = match symbol {
            Some(range) => {
                self.at += 1;
                Some(range)
            }
            None if is(self.peek(), b'{') => self.braces(),
            None => None,
        };
        let Some((least, most)) = range else { return Ok(atom) };
        let lazy = self.eat(b'?');
        if most.is_some_and(|most| most < least) {
            return Err("numbers out of order in {} quantifier".into());
        }
        let copies = most.unwrap_or(least + 1);
        if copies.saturating_mul(atom.len() + 4) > MOST_INSTRUCTIONS {
            return Err("the pattern is too large".into());
        }
        let reset = (self.groups > before).then(|| Inst::Reset(2 * (before + 1), 2 * (self.groups + 1)));
        let mut once: Vec<Inst> = reset.into_iter().collect();
        once.extend(atom);
        let mut program = Vec::new();
        (0..least).for_each(|_| program.extend(once.iter().cloned()));
        let split = |go: isize, stop: isize| if lazy { Inst::Split(stop, go) } else { Inst::Split(go, stop) };
        match most {
            None => {
                let register = self.registers;
                self.registers += 1;
                let length = once.len();
                program.push(split(1, skip(length + 4)));
                program.push(Inst::Mark(register));
                program.extend(once);
                program.push(Inst::Progress(register));
                program.push(Inst::Jump(-skip(length + 3)));
            }
            Some(most) => {
                let mut tail: Vec<Inst> = Vec::new();
                for _ in least..most {
                    let mut next = vec![split(1, skip(once.len() + tail.len() + 1))];
                    next.extend(once.iter().cloned());
                    next.extend(tail);
                    tail = next;
                }
                program.extend(tail);
            }
        }
        Ok(program)
    }

    fn atom(&mut self) -> Result<(Vec<Inst>, bool), String> {
        let unit = self.peek().unwrap_or_default();
        self.at += 1;
        let one = |inst: Inst| Ok((vec![inst], true));
        match u8::try_from(unit).ok() {
            Some(b'^') => Ok((vec![Inst::Start], false)),
            Some(b'$') => Ok((vec![Inst::End], false)),
            Some(b'.') => one(Inst::Any),
            Some(b'[') => one(Inst::Class(Box::new(self.class()?))),
            Some(b'(') => self.group(),
            Some(b'*' | b'+' | b'?') => Err("nothing to repeat".into()),
            Some(b'\\') => self.escape(),
            _ => one(Inst::Unit(unit)),
        }
    }

    fn close(&mut self) -> Result<(), String> {
        if self.eat(b')') { Ok(()) } else { Err("a ( is never closed".into()) }
    }

    fn look(&mut self, behind: bool, negate: bool) -> Result<(Vec<Inst>, bool), String> {
        let mut program = self.disjunction()?;
        self.close()?;
        program.push(Inst::Match);
        Ok((vec![Inst::Look { behind, negate, program }], !behind))
    }

    fn group(&mut self) -> Result<(Vec<Inst>, bool), String> {
        if self.eat(b'?') {
            if self.eat(b':') {
                let program = self.disjunction()?;
                self.close()?;
                return Ok((program, true));
            }
            if self.eat(b'=') {
                return self.look(false, false);
            }
            if self.eat(b'!') {
                return self.look(false, true);
            }
            if !self.eat(b'<') {
                return Err("an unknown kind of group".into());
            }
            if self.eat(b'=') {
                return self.look(true, false);
            }
            if self.eat(b'!') {
                return self.look(true, true);
            }
            while self.peek().is_some_and(|unit| unit != u16::from(b'>')) {
                self.at += 1;
            }
            if !self.eat(b'>') {
                return Err("a group name is never closed".into());
            }
        }
        self.groups += 1;
        let number = self.groups;
        let mut program = vec![Inst::Save(2 * number)];
        program.extend(self.disjunction()?);
        self.close()?;
        program.push(Inst::Save(2 * number + 1));
        Ok((program, true))
    }

    fn code(&mut self, digits: usize) -> Option<u16> {
        let part = self.source.get(self.at..self.at + digits)?;
        let value = part.iter().try_fold(0_u32, |value, unit| Some(value * 16 + hex(*unit)?))?;
        self.at += digits;
        u16::try_from(value).ok()
    }

    fn character(&mut self, unit: u16) -> u16 {
        match u8::try_from(unit).ok() {
            Some(b'n') => 10,
            Some(b'r') => 13,
            Some(b't') => 9,
            Some(b'f') => 12,
            Some(b'v') => 11,
            Some(b'0') => 0,
            Some(b'x') => self.code(2).unwrap_or(unit),
            Some(b'u') => self.code(4).unwrap_or(unit),
            Some(b'c') => match self.peek().and_then(|next| u8::try_from(next).ok()).filter(u8::is_ascii_alphabetic) {
                Some(letter) => {
                    self.at += 1;
                    u16::from(letter % 32)
                }
                None => {
                    self.at -= 1;
                    u16::from(b'\\')
                }
            },
            _ => unit,
        }
    }

    fn set(unit: u16) -> Option<(Set, bool)> {
        let letter = u8::try_from(unit).ok()?;
        let set = match letter.to_ascii_lowercase() {
            b'd' => Set::Digit,
            b'w' => Set::Word,
            b's' => Set::Space,
            _ => return None,
        };
        Some((set, letter.is_ascii_uppercase()))
    }

    fn escape(&mut self) -> Result<(Vec<Inst>, bool), String> {
        let unit = self.peek().ok_or("\\ at the end of the pattern")?;
        self.at += 1;
        if let Some(set) = Self::set(unit) {
            let class = Class { sets: vec![set], ..Class::default() };
            return Ok((vec![Inst::Class(Box::new(class))], true));
        }
        match u8::try_from(unit).ok() {
            Some(b'b') => return Ok((vec![Inst::Boundary(false)], false)),
            Some(b'B') => return Ok((vec![Inst::Boundary(true)], false)),
            Some(b'1'..=b'9') => {
                let start = self.at - 1;
                self.at = start;
                if let Some(number) = self.number().filter(|number| *number <= self.total) {
                    return Ok((vec![Inst::Back(number)], true));
                }
                self.at = start + 1;
            }
            Some(b'k') if !self.names.is_empty() && self.eat(b'<') => {
                let name: Vec<u16> = self.source[self.at..].iter().copied().take_while(|unit| *unit != u16::from(b'>')).collect();
                self.at += name.len() + 1;
                let found = self.names.iter().find(|(known, _)| *known == name);
                let number = found.map(|(_, number)| *number).ok_or("a backreference to an unknown group")?;
                return Ok((vec![Inst::Back(number)], true));
            }
            _ => {}
        }
        let unit = self.character(unit);
        Ok((vec![Inst::Unit(unit)], true))
    }

    fn member(&mut self) -> Result<Result<u16, (Set, bool)>, String> {
        let unit = self.peek().ok_or("a [ is never closed")?;
        self.at += 1;
        if unit != u16::from(b'\\') {
            return Ok(Ok(unit));
        }
        let next = self.peek().ok_or("\\ at the end of the pattern")?;
        self.at += 1;
        if let Some(set) = Self::set(next) {
            return Ok(Err(set));
        }
        Ok(Ok(if next == u16::from(b'b') { 8 } else { self.character(next) }))
    }

    fn class(&mut self) -> Result<Class, String> {
        let mut class = Class { negate: self.eat(b'^'), ..Class::default() };
        while !self.eat(b']') {
            let first = self.member()?;
            let range = is(self.peek(), b'-') && !is(self.source.get(self.at + 1).copied(), b']');
            match first {
                Err(set) => class.sets.push(set),
                Ok(low) if range => {
                    self.at += 1;
                    match self.member()? {
                        Ok(high) if high < low => return Err("a range out of order in a character class".into()),
                        Ok(high) => class.ranges.push((low, high)),
                        Err(set) => {
                            class.ranges.extend([(low, low), (u16::from(b'-'), u16::from(b'-'))]);
                            class.sets.push(set);
                        }
                    }
                }
                Ok(unit) => class.ranges.push((unit, unit)),
            }
        }
        Ok(class)
    }
}
