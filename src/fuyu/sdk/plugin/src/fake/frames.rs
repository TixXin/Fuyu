use std::collections::{BTreeMap, BTreeSet};

use fuyu_api::{Closed, Frame, Inbound, MESSAGE_LIMIT, Outbound, Point, Surface, ViewFrame, read_batch};
use fuyu_view::{Node, check};

use super::find::{Found, walk};
use super::{Fake, Press};
use crate::Plugin;

const DEFAULT_FRAME: Frame = Frame::new(640, 360, true);
const MAX_HIDDEN_FRAMES: usize = 128;

pub(super) enum FrameSync {
    Start(u64),
    Stop(u64),
    Render { id: u64, surface: Surface, frame: ViewFrame },
    Visible { surface: Surface, visible: bool },
    Closed { surface: Surface, why: Closed },
    Other,
}

impl FrameSync {
    pub(super) fn of(message: &Inbound) -> Self {
        match message {
            Inbound::Start(start) => Self::Start(start.id),
            Inbound::Stop { id } => Self::Stop(*id),
            Inbound::Render { id, surface, frame } => Self::Render {
                id: *id,
                surface: surface.clone(),
                frame: ViewFrame { area: *frame, widget: None },
            },
            Inbound::RenderWidget { id, surface, frame } => Self::Render {
                id: *id,
                surface: surface.clone(),
                frame: frame.clone(),
            },
            Inbound::Visible { surface, visible } => Self::Visible {
                surface: surface.clone(),
                visible: *visible,
            },
            Inbound::Closed { surface, why } => Self::Closed {
                surface: surface.clone(),
                why: *why,
            },
            _ => Self::Other,
        }
    }

    fn panic_target(&self, visible: &BTreeSet<Surface>) -> Option<Surface> {
        match self {
            Self::Render { surface, .. } => Some(surface.clone()),
            Self::Closed { surface, why } if drops_on_close(surface, *why, visible) => Some(surface.clone()),
            _ => None,
        }
    }
}

#[derive(Default)]
pub(super) struct Frames {
    frames: BTreeMap<Surface, (u64, ViewFrame)>,
    frame_order: u64,
    visible: BTreeSet<Surface>,
    stopping: Option<u64>,
}

impl Frames {
    fn get(&self, surface: &Surface) -> ViewFrame {
        self.frames
            .get(surface)
            .map(|(_, frame)| frame.clone())
            .unwrap_or(ViewFrame { area: DEFAULT_FRAME, widget: None })
    }

    fn remember(&mut self, surface: &Surface, frame: ViewFrame) {
        self.frame_order += 1;
        if let Some(saved) = self.frames.get_mut(surface) {
            *saved = (self.frame_order, frame);
            return;
        }
        if self.frames.len() >= MAX_HIDDEN_FRAMES && !self.visible.contains(surface) {
            let mut hidden = 0;
            let oldest = self
                .frames
                .iter()
                .filter(|(key, _)| !self.visible.contains(*key))
                .inspect(|_| hidden += 1)
                .min_by_key(|(_, (order, _))| *order)
                .filter(|_| hidden >= MAX_HIDDEN_FRAMES)
                .map(|(key, _)| key.clone());
            if let Some(key) = oldest {
                self.frames.remove(&key);
            }
        }
        self.frames.insert(surface.clone(), (self.frame_order, frame));
    }

    fn forget(&mut self, surface: &Surface) {
        self.frames.remove(surface);
    }

    fn clear(&mut self) {
        self.frames.clear();
        self.frame_order = 0;
        self.visible.clear();
    }

    fn sync(&mut self, event: FrameSync, out: &[Outbound]) {
        match event {
            FrameSync::Start(id) => {
                if succeeded(id, out) {
                    self.clear();
                }
            }
            FrameSync::Stop(id) => self.stopping = Some(id),
            FrameSync::Render { id, surface, frame } => {
                if surface.point != Point::Unknown && succeeded(id, out) {
                    self.remember(&surface, frame);
                } else {
                    self.forget(&surface);
                }
            }
            FrameSync::Visible { surface, visible } if surface.point != Point::Unknown => {
                if visible {
                    self.visible.insert(surface);
                } else {
                    self.visible.remove(&surface);
                    self.frames.remove(&surface);
                }
            }
            FrameSync::Closed { surface, why } if drops_on_close(&surface, why, &self.visible) => {
                self.frames.remove(&surface);
            }
            FrameSync::Visible { .. } | FrameSync::Closed { .. } | FrameSync::Other => {}
        }
        if let Some(id) = self.stopping
            && finished(id, out)
        {
            self.stopping = None;
            self.clear();
        }
    }
}

struct Armed<'a> {
    frames: &'a mut Frames,
    target: Option<Surface>,
}

impl Drop for Armed<'_> {
    fn drop(&mut self) {
        if let Some(surface) = &self.target {
            self.frames.forget(surface);
        }
    }
}

fn drops_on_close(surface: &Surface, why: Closed, visible: &BTreeSet<Surface>) -> bool {
    surface.point != Point::Unknown
        && (!(surface.point == Point::Window && why == Closed::HandedBack) || !visible.contains(surface))
}

fn succeeded(id: u64, out: &[Outbound]) -> bool {
    out.iter().any(|m| matches!(m, Outbound::Done { id: done, .. } if *done == id))
        && !out.iter().any(|m| matches!(m, Outbound::Failed { id: failed, .. } if *failed == id))
}

fn finished(id: u64, out: &[Outbound]) -> bool {
    out.iter().any(|m| matches!(m, Outbound::Done { id: got, .. } | Outbound::Failed { id: got, .. } if *got == id))
}

impl<P: Plugin> Fake<P> {
    pub(super) fn turn_with_frames(&mut self, sync: FrameSync, wire: &[u8]) -> Vec<Outbound> {
        let target = sync.panic_target(&self.frames.visible);
        let mut armed = Armed {
            frames: &mut self.frames,
            target,
        };
        let out = self.runtime.turn(read_batch(wire));
        for one in &out {
            let size = serde_json::to_vec(one).expect("outbound").len();
            assert!(size + 2 <= MESSAGE_LIMIT, "插件发出的一条消息有 {size} 字节，最多 {MESSAGE_LIMIT}");
        }
        armed.target = None;
        drop(armed);
        self.frames.sync(sync, &out);
        out
    }

    /// 要某一块的界面树。已有这一实例的帧就沿用它，没有就用默认 `640×360` 深色帧。
    /// 画不出来（超限、能点的没名字）就 panic。
    pub fn render(&mut self, surface: &Surface) -> Node {
        let frame = self.frames.get(surface);
        self.render_with_frame(surface, frame)
    }

    /// 按给定的 [`ViewFrame`] 画某一块并返回通过检查的界面树。成功后再调 [`Fake::render`]、
    /// [`Fake::click`]、[`Fake::texts`] 等会沿用这一实例的帧，直到隐藏、关闭、停机或被未显示帧上限挤掉。
    ///
    /// 普通窗口传 `Surface::new(Point::Window, "dock#left")` 等配 `widget: None`；桌面和首页组件传
    /// `Surface::new(Point::Widget, id).with_instance(Some(instance))`，并让 `frame.widget` 的
    /// `instance` 与之一致（桌面如 `"desktop/1"` 配 `place: "desktop"`，首页如 `"1"` 配 `place: "home"`）。
    /// 实例不匹配、回包失败或树通不过检查时 panic。
    pub fn render_with_frame(&mut self, surface: &Surface, frame: ViewFrame) -> Node {
        let node: Node = self.ask(|id| match frame.widget {
            Some(_) => Inbound::RenderWidget { id, surface: surface.clone(), frame },
            None => Inbound::Render { id, surface: surface.clone(), frame: frame.area },
        });
        if let Err(broken) = check(&node) {
            self.frames.forget(surface);
            panic!("{broken}");
        }
        self.forget_gone(surface, &node);
        node
    }

    pub(super) fn forget_gone(&mut self, surface: &Surface, tree: &Node) {
        let mut there = Vec::new();
        walk(tree, None, &mut |found| {
            if let Found::Button(button, row) = found {
                there.push(Press::of(surface, button, row));
            }
        });
        let now = self.now;
        self.asking.retain(|(press, until)| *until > now && (press.surface != *surface || there.contains(press)));
    }

    pub fn show(&mut self, surface: &Surface) {
        self.send(Inbound::Visible { surface: surface.clone(), visible: true });
    }

    pub fn hide(&mut self, surface: &Surface) {
        self.asking.retain(|(press, _)| press.surface != *surface);
        self.send(Inbound::Visible { surface: surface.clone(), visible: false });
    }
}
