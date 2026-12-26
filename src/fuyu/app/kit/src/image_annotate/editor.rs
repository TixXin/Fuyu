use std::time::Duration;

use super::mark::{Change, Dot, Handle, Kind, Mark, Style, Tool, mark_at, redaction_at};
use crate::theme::Motion;

const HIT: f32 = 4.0;
const REACH: f32 = 7.0;
const PATIENCE: Duration = Motion::STANDARD.discard;
const SAME_PRESS: Duration = Motion::STANDARD.echo;
const REMEMBERED: usize = 200;

#[derive(Clone, Debug, PartialEq)]
pub struct Typing {
    pub at: Dot,
    pub index: Option<usize>,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Down {
    Drawing,
    Dragging,
    Typing(Typing),
    Changed,
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Escape {
    Unpicked,
    Dropped,
    Ask,
    Leave,
    Ignored,
}

struct Drag {
    index: usize,
    handle: Option<Handle>,
    from: Dot,
    now: Mark,
}

pub struct Editor {
    tools: Vec<Tool>,
    tool: Option<Tool>,
    style: Style,
    scale: f32,
    given: Vec<Mark>,
    marks: Vec<Mark>,
    past: Vec<Vec<Mark>>,
    future: Vec<Vec<Mark>>,
    picked: Option<usize>,
    drag: Option<Drag>,
    draft: Option<Mark>,
    asked: Option<Duration>,
    version: u64,
}

impl Editor {
    pub fn new(tools: &[Tool], style: Style, marks: Vec<Mark>, scale: f32) -> Self {
        let wanted = if tools.is_empty() { &Tool::ALL[..] } else { tools };
        let tools = Tool::ALL.into_iter().filter(|tool| wanted.contains(tool)).collect();
        let scale = if scale.is_finite() { scale.clamp(0.5, 8.0) } else { 1.0 };
        Self { tools, tool: None, style, scale, given: marks.clone(), marks, past: Vec::new(), future: Vec::new(), picked: None, drag: None, draft: None, asked: None, version: 0 }
    }

    pub fn tools(&self) -> &[Tool] {
        &self.tools
    }

    pub fn tool(&self) -> Option<Tool> {
        self.tool
    }

    pub fn style(&self) -> Style {
        self.style
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }

    pub fn marks(&self) -> &[Mark] {
        &self.marks
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn dirty(&self) -> bool {
        self.marks != self.given
    }

    pub fn asking(&self) -> bool {
        self.asked.is_some()
    }

    pub fn busy(&self) -> bool {
        self.draft.is_some() || self.drag.is_some()
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    pub fn picked(&self) -> Option<&Mark> {
        match &self.drag {
            Some(drag) => Some(&drag.now),
            None => self.picked.and_then(|index| self.marks.get(index)),
        }
    }

    pub(super) fn has_settled(&self) -> bool {
        self.marks.len() > usize::from(self.drag.is_some())
    }

    pub fn settled(&self) -> Vec<Mark> {
        let dragged = self.drag.as_ref().map(|drag| drag.index);
        self.marks.iter().enumerate().filter(|(index, _)| Some(*index) != dragged).map(|(_, mark)| mark.clone()).collect()
    }

    pub fn live(&self) -> Option<&Mark> {
        self.drag.as_ref().map(|drag| &drag.now).or(self.draft.as_ref())
    }

    pub fn choose(&mut self, tool: Tool) {
        if !self.tools.contains(&tool) {
            return;
        }
        self.cancel();
        self.tool = (self.tool != Some(tool)).then_some(tool);
        self.picked = None;
    }

    pub fn down(&mut self, at: Dot) -> Down {
        self.cancel();
        if self.tool == Some(Tool::Text) {
            return Down::Typing(Typing { at, index: None, text: String::new() });
        }
        if let Some(tool) = self.tool {
            let Some(mark) = Mark::start(tool, at, self.style, self.scale, &self.marks) else { return Down::Nothing };
            if tool == Tool::Number {
                self.add(vec![mark]);
                return Down::Changed;
            }
            self.draft = Some(mark);
            return Down::Drawing;
        }
        if let Some(index) = redaction_at(&self.marks, at) {
            self.remove(index);
            return Down::Changed;
        }
        let handle = self.picked.and_then(|index| {
            let reach = REACH * self.scale;
            let found = self.marks.get(index)?.handles().into_iter().find(|(_, place)| place.distance(at) <= reach)?;
            Some((index, found.0))
        });
        let taken = handle.map(|(index, handle)| (index, Some(handle))).or_else(|| mark_at(&self.marks, at, HIT * self.scale).map(|index| (index, None)));
        self.picked = taken.map(|(index, _)| index);
        let Some((index, handle)) = taken else { return Down::Nothing };
        self.drag = Some(Drag { index, handle, from: at, now: self.marks[index].clone() });
        self.version += 1;
        Down::Dragging
    }

    pub fn moved(&mut self, to: Dot, snap: bool) {
        if let Some(draft) = &mut self.draft {
            draft.extend(to, snap);
        }
        if let Some(drag) = &mut self.drag
            && to != drag.from
        {
            let mark = &self.marks[drag.index];
            drag.now = match drag.handle {
                Some(handle) => mark.dragged(handle, to),
                None => mark.moved(to.x - drag.from.x, to.y - drag.from.y),
            };
        }
    }

    pub fn up(&mut self) -> bool {
        if let Some(draft) = self.draft.take() {
            if !draft.meaningful() {
                return false;
            }
            self.add(vec![draft]);
            return true;
        }
        let Some(drag) = self.drag.take() else { return false };
        self.version += 1;
        if self.marks.get(drag.index) == Some(&drag.now) {
            return false;
        }
        self.replace(drag.index, drag.now);
        true
    }

    pub fn cancel(&mut self) {
        self.draft = None;
        if self.drag.take().is_some() {
            self.version += 1;
        }
    }

    pub fn edit_at(&self, at: Dot) -> Option<Typing> {
        let index = mark_at(&self.marks, at, HIT * self.scale)?;
        match &self.marks[index].kind {
            Kind::Text { at, text, .. } => Some(Typing { at: *at, index: Some(index), text: text.clone() }),
            _ => None,
        }
    }

    pub fn typed(&mut self, typing: &Typing, text: &str) -> bool {
        let kept = text.trim_end();
        let empty = kept.trim().is_empty();
        match typing.index {
            None if empty => false,
            None => {
                let mark = Mark::text(typing.at, kept, self.style, self.scale);
                self.add(vec![mark]);
                true
            }
            Some(index) => {
                let Some(Mark { kind: Kind::Text { text: old, .. }, .. }) = self.marks.get(index) else { return false };
                if empty {
                    self.remove(index);
                    return true;
                }
                if old == kept {
                    return false;
                }
                let mut next = self.marks[index].clone();
                if let Kind::Text { text, .. } = &mut next.kind {
                    *text = kept.to_owned();
                }
                self.replace(index, next);
                true
            }
        }
    }

    pub fn restyle(&mut self, change: Change) -> bool {
        self.style.color = change.color.unwrap_or(self.style.color);
        self.style.level = change.level.unwrap_or(self.style.level);
        self.style.fill = change.fill.unwrap_or(self.style.fill);
        self.style.boxed = change.boxed.unwrap_or(self.style.boxed);
        let Some(index) = self.picked else { return false };
        let Some(mark) = self.marks.get(index) else { return false };
        let next = mark.restyled(change, self.scale);
        if next == *mark {
            return false;
        }
        self.replace(index, next);
        true
    }

    pub fn delete(&mut self) -> bool {
        let Some(index) = self.picked else { return false };
        self.cancel();
        self.remove(index);
        true
    }

    pub fn add(&mut self, marks: Vec<Mark>) {
        if marks.is_empty() {
            return;
        }
        let mut next = self.marks.clone();
        next.extend(marks);
        self.commit(next);
    }

    pub fn remove(&mut self, index: usize) {
        if index >= self.marks.len() {
            return;
        }
        let mut next = self.marks.clone();
        next.remove(index);
        self.picked = None;
        self.commit(next);
    }

    pub fn patch(&mut self, patches: Vec<Mark>) {
        let shown: Vec<&Mark> = self.marks.iter().filter(|mark| mark.is_patch()).collect();
        let same = shown.len() == patches.len() && shown.iter().zip(&patches).all(|(shown, new)| *shown == new);
        if same && patches.is_empty() {
            return;
        }
        let mut next = if same { Vec::new() } else { patches };
        next.extend(self.marks.iter().filter(|mark| !mark.is_patch()).cloned());
        self.cancel();
        self.picked = None;
        self.commit(next);
    }

    pub fn unpatch(&mut self) -> bool {
        if !self.marks.iter().any(Mark::is_patch) {
            return false;
        }
        self.marks.retain(|mark| !mark.is_patch());
        self.picked = None;
        self.version += 1;
        true
    }

    fn replace(&mut self, index: usize, mark: Mark) {
        let mut next = self.marks.clone();
        next[index] = mark;
        self.commit(next);
    }

    fn commit(&mut self, next: Vec<Mark>) {
        self.past.push(std::mem::replace(&mut self.marks, next));
        if self.past.len() > REMEMBERED {
            self.past.remove(0);
        }
        self.future.clear();
        self.asked = None;
        self.version += 1;
    }

    pub fn undo(&mut self) -> bool {
        self.cancel();
        let Some(previous) = self.past.pop() else { return false };
        self.future.push(std::mem::replace(&mut self.marks, previous));
        self.picked = None;
        self.version += 1;
        true
    }

    pub fn redo(&mut self) -> bool {
        self.cancel();
        let Some(next) = self.future.pop() else { return false };
        self.past.push(std::mem::replace(&mut self.marks, next));
        self.picked = None;
        self.version += 1;
        true
    }

    pub fn back(&mut self) -> bool {
        self.cancel();
        if self.picked.take().is_some() {
            return true;
        }
        self.tool.take().is_some()
    }

    pub fn escape(&mut self, now: Duration, held: bool) -> Escape {
        if held && self.asked.is_some() {
            return Escape::Ignored;
        }
        self.cancel();
        if self.picked.take().is_some() {
            return Escape::Unpicked;
        }
        if self.tool.take().is_some() {
            return Escape::Dropped;
        }
        if !self.dirty() {
            return Escape::Leave;
        }
        if held {
            return Escape::Ignored;
        }
        match self.asked.map(|asked| now.saturating_sub(asked)) {
            Some(since) if since < SAME_PRESS => Escape::Ignored,
            Some(since) if since <= PATIENCE => Escape::Leave,
            _ => {
                self.asked = Some(now);
                Escape::Ask
            }
        }
    }

    pub fn forget_asking(&mut self, now: Duration) {
        if self.asked.is_some_and(|asked| now.saturating_sub(asked) >= PATIENCE) {
            self.asked = None;
        }
    }
}
