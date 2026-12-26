use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::{Arc, Mutex}};

use gpui::{App, Context, Global, RenderImage, Task, Window};

use super::{Cut, Editor, Kind, Letters, Mark, Mask, Picture, compose, texture};

#[derive(Default)]
struct LargeImages(Arc<Mutex<()>>);

impl Global for LargeImages {}

#[derive(Clone, Default)]
struct Glyphs(HashMap<(String, u32), Arc<Mask>>);

impl Letters for Glyphs {
    fn mask(&self, text: &str, size: f32) -> Option<Mask> {
        self.0.get(&(text.to_owned(), size.to_bits())).map(|mask| (**mask).clone())
    }
}

impl Glyphs {
    fn prepare(&mut self, marks: &[Mark], letters: &dyn Letters) -> Self {
        let mut next = Self::default();
        let mut add = |line: &str, size: f32| {
            let key = (line.to_owned(), size.to_bits());
            if let std::collections::hash_map::Entry::Vacant(slot) = next.0.entry(key)
                && let Some(mask) = self.0.remove(slot.key()).or_else(|| letters.mask(line, size).map(Arc::new))
            {
                slot.insert(mask);
            }
        };
        for mark in marks {
            match &mark.kind {
                Kind::Text { text, .. } => text.split('\n').filter(|line| !line.is_empty()).for_each(|line| add(line, mark.size)),
                Kind::Number { value, .. } => add(&value.to_string(), mark.size * 1.1),
                Kind::Patch { lines, .. } => lines.iter().for_each(|line| add(line, mark.size)),
                _ => {}
            }
        }
        *self = next.clone();
        next
    }
}

#[derive(PartialEq)]
enum Frame {
    Base,
    Marked(u64, Cut),
    Over(u64, Cut, Mark, Cut),
}

type Image = Arc<RenderImage>;

pub(crate) struct Layers {
    picture: Arc<Picture>,
    pub(crate) letters: Rc<dyn Letters>,
    glyphs: RefCell<Glyphs>,
    large: Arc<Mutex<()>>,
    pub(crate) base: Option<Image>,
    pub(crate) marked: Option<(u64, Cut, Image)>,
    pub(crate) over: Option<(u64, Cut, Mark, Cut, Image)>,
    gone: Vec<Image>,
    work: Option<Task<()>>,
    ready: Option<(Frame, Option<Image>)>,
    failed: Option<Frame>,
    generation: u64,
}

impl Layers {
    pub(crate) fn new(picture: &Arc<Picture>, letters: Rc<dyn Letters>, cx: &mut App) -> Self {
        Self {
            picture: Arc::clone(picture),
            letters,
            glyphs: RefCell::default(),
            large: Arc::clone(&cx.default_global::<LargeImages>().0),
            base: None,
            marked: None,
            over: None,
            gone: Vec::new(),
            work: None,
            ready: None,
            failed: None,
            generation: 0,
        }
    }

    pub(crate) fn gone_all(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.ready = None;
        self.failed = None;
        self.gone.extend(self.marked.take().map(|held| held.2));
        self.gone.extend(self.over.take().map(|held| held.4));
    }

    pub(crate) fn release(&mut self, cx: &mut App) {
        self.gone_all();
        self.gone.extend(self.base.take());
        for image in self.gone.drain(..) {
            cx.drop_image(image, None);
        }
    }

    fn make<T: Send + 'static>(&self, marks: Vec<Mark>, cx: &App, run: impl FnOnce(&Picture, Vec<Mark>, &Glyphs) -> T + Send + 'static) -> Task<T> {
        let picture = Arc::clone(&self.picture);
        let glyphs = self.glyphs.borrow_mut().prepare(&marks, self.letters.as_ref());
        let large = (picture.width() * picture.height() > super::paint::STRIP_PIXELS).then(|| Arc::clone(&self.large));
        cx.background_executor().spawn(async move {
            let _guard = large.as_ref().map(|lock| lock.lock().unwrap_or_else(|error| error.into_inner()));
            run(&picture, marks, &glyphs)
        })
    }

    pub(crate) fn export(&self, marks: Vec<Mark>, area: Cut, cx: &App) -> Task<Option<(Picture, Vec<Mark>)>> {
        self.make(marks, cx, move |source, marks, glyphs| {
            let picture = compose(source, &marks, area, area, glyphs)?;
            Some((picture, marks))
        })
    }

    fn next(&mut self, editor: &Editor, area: Option<Cut>) -> Option<Frame> {
        let version = editor.version();
        let marked = area.filter(|_| editor.has_settled());
        if marked.is_none() || self.marked.as_ref().is_some_and(|held| Some(held.1) != marked) {
            self.gone.extend(self.marked.take().map(|held| held.2));
        }
        let live = editor.live().zip(area).and_then(|(mark, area)| {
            let cut = match mark.kind {
                Kind::Spotlight { .. } => area,
                _ => Cut::around(mark.bounds().grown(mark.size * 4.0 + 2.0)).overlap(area)?,
            };
            Some((mark, area, cut))
        });
        if live.is_none() || self.over.as_ref().is_some_and(|held| held.0 != version || Some(held.1) != area) {
            self.gone.extend(self.over.take().map(|held| held.4));
        }
        if self.work.is_some() {
            return None;
        }
        if self.base.is_none() && marked != Some(self.picture.whole()) {
            return Some(Frame::Base);
        }
        if let Some(area) = marked
            && self.marked.as_ref().is_none_or(|held| held.0 != version)
        {
            return Some(Frame::Marked(version, area));
        }
        let (mark, area, cut) = live?;
        if self.over.as_ref().is_some_and(|held| held.2 == *mark && held.3 == cut) {
            return None;
        }
        Some(Frame::Over(version, area, mark.clone(), cut))
    }

    fn accept(&mut self, frame: Frame, image: Image) {
        match frame {
            Frame::Base => self.base = Some(image),
            Frame::Marked(version, area) => self.gone.extend(self.marked.replace((version, area, image)).map(|held| held.2)),
            Frame::Over(version, area, mark, cut) => self.gone.extend(self.over.replace((version, area, mark, cut, image)).map(|held| held.4)),
        }
    }

    pub(crate) fn refresh<T: 'static>(&mut self, editor: &Editor, area: Option<Cut>, window: &mut Window, cx: &mut Context<T>, layers: fn(&mut T) -> &mut Self) {
        let mut next = self.next(editor, area);
        if let Some((key, result)) = self.ready.take()
            && next.as_ref() == Some(&key)
        {
            if let Some(image) = result {
                self.accept(key, image);
                next = self.next(editor, area);
            } else {
                self.failed = Some(key);
            }
        }
        for image in self.gone.drain(..) {
            cx.drop_image(image, Some(window));
        }
        let Some(key) = next.filter(|key| self.failed.as_ref() != Some(key)) else { return };
        let (marks, job) = match &key {
            Frame::Base => (Vec::new(), None),
            Frame::Marked(_, area) => (editor.settled(), Some((*area, *area))),
            Frame::Over(_, area, mark, cut) => {
                let mut marks = editor.settled();
                marks.push(mark.clone());
                (marks, Some((*area, *cut)))
            }
        };
        let generation = self.generation;
        let made = self.make(marks, cx, move |source, marks, glyphs| match job {
            None => texture(source),
            Some((area, cut)) => texture(&compose(source, &marks, area, cut, glyphs)?),
        });
        self.work = Some(cx.spawn(async move |view, cx| {
            let result = made.await;
            let _ = view.update(cx, |view, cx| {
                let layers = layers(view);
                layers.work = None;
                if generation == layers.generation {
                    layers.ready = Some((key, result));
                }
                cx.notify();
            });
        }));
    }
}
