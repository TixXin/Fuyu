use std::sync::{Arc, Weak};

use super::settings::TrayStyle;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IslandNow {
    #[default]
    Shown,
    Behind,
    Hidden,
    Off,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asker {
    Card,
    Menu,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IslandStep {
    Hide,
    Raise,
    Show { focused: bool },
    TurnOn,
    TurnOff,
}

impl IslandNow {
    pub fn at_start(off: bool) -> Self {
        if off { Self::Off } else { Self::Shown }
    }

    pub fn after_fold(self, off: bool, open: bool) -> Self {
        if off && !open { Self::Off } else { self }
    }

    pub fn is_shown(self) -> bool {
        matches!(self, Self::Shown | Self::Behind)
    }
}

impl IslandStep {
    pub fn leads_to(self) -> IslandNow {
        match self {
            Self::Hide => IslandNow::Hidden,
            Self::TurnOff => IslandNow::Off,
            Self::Raise | Self::Show { .. } | Self::TurnOn => IslandNow::Shown,
        }
    }
}

pub fn island_step(now: IslandNow, asker: Asker) -> IslandStep {
    match (now, asker) {
        (IslandNow::Behind, Asker::Card) => IslandStep::Raise,
        (IslandNow::Shown | IslandNow::Behind, _) => IslandStep::Hide,
        (IslandNow::Hidden, _) => IslandStep::Show {
            focused: asker == Asker::Menu,
        },
        (IslandNow::Off, _) => IslandStep::TurnOn,
    }
}

#[derive(Clone, Debug)]
pub struct PageBinding(Arc<PageOwner>);

#[derive(Debug)]
enum PageOwner {
    Home,
    Plugin(Weak<dyn Send + Sync>),
}

impl PageBinding {
    pub fn home() -> Self {
        Self(Arc::new(PageOwner::Home))
    }

    pub fn plugin<T: Send + Sync + 'static>(owner: &Arc<T>) -> Self {
        Self(Arc::new(PageOwner::Plugin(Arc::<T>::downgrade(owner))))
    }

    pub fn is_home(&self) -> bool {
        matches!(*self.0, PageOwner::Home)
    }

    pub fn belongs_to<T: Send + Sync + 'static>(&self, owner: &Arc<T>) -> bool {
        let weak: Weak<dyn Send + Sync> = Arc::<T>::downgrade(owner);
        matches!(&*self.0, PageOwner::Plugin(original) if original.ptr_eq(&weak))
    }
}

impl PartialEq for PageBinding {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for PageBinding {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Deed {
    Island(IslandStep),
    Quiet(bool),
    StartWithSystem(bool),
    Switch {
        plugin: String,
        id: String,
        on: bool,
    },
    Feature {
        plugin: String,
        id: String,
        choice: Option<String>,
    },
    TurnOnFeature {
        plugin: String,
        id: String,
    },
    Page {
        key: String,
    },
    BoundPage {
        key: String,
        binding: PageBinding,
    },
    Command {
        plugin: String,
        id: String,
    },
    Retry {
        plugin: String,
    },
    Settings,
    PluginSettings,
    Update(String),
    Restart,
    Quit,
}

impl Deed {
    pub fn keeps_card(&self) -> bool {
        matches!(
            self,
            Self::Island(_)
                | Self::Quiet(_)
                | Self::StartWithSystem(_)
                | Self::Switch { .. }
                | Self::Retry { .. }
        )
    }

    pub fn needs_clear_screen(&self) -> bool {
        matches!(self, Self::Feature { .. } | Self::Command { .. })
    }
}

pub fn feature_deed(plugin: &str, id: &str, on: bool, choice: Option<&str>) -> Deed {
    let (plugin, id) = (plugin.to_owned(), id.to_owned());
    if on {
        let choice = choice.map(str::to_owned);
        Deed::Feature { plugin, id, choice }
    } else {
        Deed::TurnOnFeature { plugin, id }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Contents {
    pub pages: usize,
    pub switches: usize,
    pub cards: usize,
    pub commands: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Head,
    Main,
    Pages,
    Switches,
    Cards,
    Calm,
    Commands,
    Rows,
    Foot,
}

impl TrayStyle {
    pub fn features(self) -> usize {
        match self {
            Self::Entry | Self::Compact => 3,
            Self::Status => 2,
        }
    }
}

pub fn parts(style: TrayStyle, has: Contents) -> Vec<Part> {
    let when = |part: Part, count: usize| (count > 0).then_some(part);
    let cards = when(Part::Cards, has.cards);
    let commands = when(Part::Commands, has.commands);
    let order = match style {
        TrayStyle::Entry => vec![
            Some(Part::Head),
            Some(Part::Main),
            when(Part::Pages, has.pages),
            when(Part::Switches, has.switches),
            cards,
            commands,
            Some(Part::Foot),
        ],
        TrayStyle::Status => vec![
            Some(Part::Head),
            cards.or(Some(Part::Calm)),
            Some(Part::Main),
            commands,
            Some(Part::Foot),
        ],
        TrayStyle::Compact => vec![
            Some(Part::Head),
            Some(Part::Main),
            cards,
            commands,
            Some(Part::Rows),
        ],
    };
    order.into_iter().flatten().collect()
}
