use super::{Class, Inst, Set};

const MOST_FRAMES: usize = 1_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooSlow;

enum Frame {
    Branch(usize, usize),
    Restore(usize, Option<usize>),
}

pub(super) struct Machine<'a> {
    pub text: &'a [u16],
    pub ignore_case: bool,
}

fn line_end(unit: u16) -> bool {
    matches!(unit, 10 | 13 | 0x2028 | 0x2029)
}

fn space(unit: u16) -> bool {
    char::from_u32(u32::from(unit)).is_some_and(|c| c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}'))
}

fn word(unit: u16) -> bool {
    u8::try_from(unit).is_ok_and(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn single(mut letters: impl Iterator<Item = char>) -> Option<u16> {
    let first = letters.next()?;
    if letters.next().is_some() {
        return None;
    }
    u16::try_from(u32::from(first)).ok()
}

fn fold(unit: u16) -> u16 {
    let Some(letter) = char::from_u32(u32::from(unit)) else { return unit };
    match single(letter.to_uppercase()) {
        Some(upper) if unit >= 128 && upper < 128 => unit,
        Some(upper) => upper,
        None => unit,
    }
}

fn lower(unit: u16) -> u16 {
    char::from_u32(u32::from(unit)).and_then(|letter| single(letter.to_lowercase())).unwrap_or(unit)
}

impl Machine<'_> {
    fn same(&self, a: u16, b: u16) -> bool {
        a == b || (self.ignore_case && fold(a) == fold(b))
    }

    fn contains(&self, class: &Class, unit: u16) -> bool {
        let within = |unit: u16| class.ranges.iter().any(|(low, high)| (*low..=*high).contains(&unit));
        let mut found = within(unit) || (self.ignore_case && (within(fold(unit)) || within(lower(unit))));
        found = found
            || class.sets.iter().any(|(set, negate)| {
                let inside = match set {
                    Set::Digit => (0x30..=0x39).contains(&unit),
                    Set::Word => word(unit),
                    Set::Space => space(unit),
                };
                inside != *negate
            });
        found != class.negate
    }

    fn boundary(&self, at: usize) -> bool {
        let before = at.checked_sub(1).and_then(|at| self.text.get(at)).is_some_and(|unit| word(*unit));
        let after = self.text.get(at).is_some_and(|unit| word(*unit));
        before != after
    }

    fn behind(&self, program: &[Inst], at: usize, slots: &mut [Option<usize>], budget: &mut u64) -> Result<bool, TooSlow> {
        let mut ending = program.to_vec();
        ending.pop();
        ending.extend([Inst::Ends, Inst::Match]);
        for start in (0..=at).rev() {
            let mut copy = slots.to_vec();
            if self.run_to(&ending, start, &mut copy, budget, Some(at))?.is_some() {
                slots.copy_from_slice(&copy);
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub fn run(&self, program: &[Inst], at: usize, slots: &mut [Option<usize>], budget: &mut u64) -> Result<Option<usize>, TooSlow> {
        self.run_to(program, at, slots, budget, None)
    }

    fn run_to(&self, program: &[Inst], mut at: usize, slots: &mut [Option<usize>], budget: &mut u64, end: Option<usize>) -> Result<Option<usize>, TooSlow> {
        let mut stack: Vec<Frame> = Vec::new();
        let mut pc = 0_usize;
        loop {
            *budget = budget.checked_sub(1).ok_or(TooSlow)?;
            if stack.len() > MOST_FRAMES {
                return Err(TooSlow);
            }
            let mut next = pc + 1;
            let set = |slot: usize, value: Option<usize>, slots: &mut [Option<usize>], stack: &mut Vec<Frame>| {
                stack.push(Frame::Restore(slot, slots[slot]));
                slots[slot] = value;
            };
            let ok = match &program[pc] {
                Inst::Unit(unit) => {
                    let found = self.text.get(at).is_some_and(|here| self.same(*here, *unit));
                    at += usize::from(found);
                    found
                }
                Inst::Any => {
                    let found = self.text.get(at).is_some_and(|here| !line_end(*here));
                    at += usize::from(found);
                    found
                }
                Inst::Class(class) => {
                    let found = self.text.get(at).is_some_and(|here| self.contains(class, *here));
                    at += usize::from(found);
                    found
                }
                Inst::Start => at == 0,
                Inst::End => at == self.text.len(),
                Inst::Boundary(negate) => self.boundary(at) != *negate,
                Inst::Save(slot) => {
                    set(*slot, Some(at), slots, &mut stack);
                    true
                }
                Inst::Reset(from, to) => {
                    for slot in *from..*to {
                        set(slot, None, slots, &mut stack);
                    }
                    true
                }
                Inst::Split(first, second) => {
                    next = pc.wrapping_add_signed(*first);
                    stack.push(Frame::Branch(pc.wrapping_add_signed(*second), at));
                    true
                }
                Inst::Jump(offset) => {
                    next = pc.wrapping_add_signed(*offset);
                    true
                }
                Inst::Mark(register) => {
                    set(*register, Some(at), slots, &mut stack);
                    true
                }
                Inst::Progress(register) => slots[*register] != Some(at),
                Inst::Back(group) => match slots[2 * group].zip(slots[2 * group + 1]) {
                    None => true,
                    Some((from, to)) => {
                        let length = to.saturating_sub(from);
                        *budget = budget.checked_sub(length as u64).ok_or(TooSlow)?;
                        let found = self.text.get(at..at + length).is_some_and(|here| here.iter().zip(&self.text[from..to]).all(|(a, b)| self.same(*a, *b)));
                        at += if found { length } else { 0 };
                        found
                    }
                },
                Inst::Look { behind, negate, program } => {
                    let mut copy = slots.to_vec();
                    let found = if *behind { self.behind(program, at, &mut copy, budget)? } else { self.run(program, at, &mut copy, budget)?.is_some() };
                    if found && !*negate {
                        for (slot, value) in copy.into_iter().enumerate() {
                            if slots[slot] != value {
                                set(slot, value, slots, &mut stack);
                            }
                        }
                    }
                    found != *negate
                }
                Inst::Ends => end == Some(at),
                Inst::Match => return Ok(Some(at)),
            };
            if ok {
                pc = next;
                continue;
            }
            loop {
                match stack.pop() {
                    Some(Frame::Restore(slot, value)) => slots[slot] = value,
                    Some(Frame::Branch(to, from)) => {
                        (pc, at) = (to, from);
                        break;
                    }
                    None => return Ok(None),
                }
            }
        }
    }
}
