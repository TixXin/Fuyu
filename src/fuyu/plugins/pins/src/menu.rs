use fuyu_system_capture::pin_window::MenuEntry;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Copy,
    Save,
    Actual,
    Annotate,
    Text,
    Left,
    Right,
    FlipX,
    FlipY,
    Beautify,
    Fold,
    Through,
    Hide,
    Close,
    CloseAll,
}

const ORDER: [Command; 15] = [
    Command::Copy,
    Command::Save,
    Command::Actual,
    Command::Annotate,
    Command::Text,
    Command::Left,
    Command::Right,
    Command::FlipX,
    Command::FlipY,
    Command::Beautify,
    Command::Fold,
    Command::Through,
    Command::Hide,
    Command::Close,
    Command::CloseAll,
];

impl Command {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Copy => "copy",
            Self::Save => "save",
            Self::Actual => "actual",
            Self::Annotate => "annotate",
            Self::Text => "text",
            Self::Left => "left",
            Self::Right => "right",
            Self::FlipX => "flipX",
            Self::FlipY => "flipY",
            Self::Beautify => "beautify",
            Self::Fold => "fold",
            Self::Through => "through",
            Self::Hide => "hide",
            Self::Close => "close",
            Self::CloseAll => "closeAll",
        }
    }

    pub fn of(id: &str) -> Option<Self> {
        ORDER.into_iter().find(|command| command.id() == id)
    }

    const fn key(self) -> Option<&'static str> {
        match self {
            Self::Copy => Some("Ctrl+C"),
            Self::Save => Some("Ctrl+S"),
            Self::Actual => Some("Ctrl+0"),
            Self::Annotate => Some("Space"),
            Self::Text => Some("O"),
            Self::Left => Some("1"),
            Self::Right => Some("2"),
            Self::FlipX => Some("3"),
            Self::FlipY => Some("4"),
            Self::Fold => Some("M"),
            Self::Hide => Some("T"),
            Self::Close => Some("Escape"),
            Self::Beautify | Self::Through | Self::CloseAll => None,
        }
    }

    pub const fn needs_open(self) -> bool {
        matches!(self, Self::Actual | Self::Annotate | Self::Left | Self::Right | Self::FlipX | Self::FlipY | Self::Beautify)
    }

    const fn starts_group(self) -> bool {
        matches!(self, Self::Annotate | Self::Through | Self::Close)
    }
}

pub fn entries(folded: bool, at_actual_size: bool, t: impl Fn(&str) -> String) -> Vec<MenuEntry> {
    ORDER
        .into_iter()
        .map(|command| {
            let name = if command == Command::Fold && folded { "unfold" } else { command.id() };
            MenuEntry::new()
                .with_id(command.id().to_owned())
                .with_label(t(&format!("menu.{name}")))
                .with_keys(command.key().into_iter().map(str::to_owned).collect())
                .with_disabled((folded && command.needs_open()) || (at_actual_size && command == Command::Actual))
                .with_separated(command.starts_group())
        })
        .collect()
}
