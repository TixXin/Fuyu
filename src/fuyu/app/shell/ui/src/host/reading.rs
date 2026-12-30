#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BannerReading {
    Legacy,
    Unknown,
    NoLists(u64),
    Waiting(u64),
    SeenAll(u64),
}

impl BannerReading {
    pub(crate) fn ready(self) -> bool {
        matches!(self, Self::Legacy | Self::NoLists(_) | Self::SeenAll(_))
    }

    pub fn generation(self) -> Option<u64> {
        match self {
            Self::Legacy | Self::Unknown => None,
            Self::NoLists(id) | Self::Waiting(id) | Self::SeenAll(id) => Some(id),
        }
    }
}
