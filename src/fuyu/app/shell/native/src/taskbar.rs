use crate::screen::Pixels;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskbarPart {
    Tray(Pixels),
    Other(Pixels),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Taskbar {
    pub id: isize,
    pub area: Pixels,
    pub screen: Pixels,
    pub scale: f32,
    pub primary: bool,
    pub covered: bool,
    pub light: bool,
    pub parts: Option<Vec<TaskbarPart>>,
}
