use fuyu_system_capture::screen::{Display, Rect};
use serde::{Deserialize, Deserializer, Serialize};

const MOST: usize = 8;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Spot {
    #[serde(default)]
    display: String,
    area: Rect,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(transparent)]
pub struct Last(Vec<Spot>);

#[derive(Deserialize)]
#[serde(untagged)]
enum Stored {
    Spots(Vec<Spot>),
    Area(Rect),
}

impl<'de> Deserialize<'de> for Last {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let spots = match Option::<Stored>::deserialize(deserializer)? {
            Some(Stored::Spots(spots)) => spots,
            Some(Stored::Area(area)) => vec![Spot { display: String::new(), area }],
            None => Vec::new(),
        };
        Ok(Self(spots.into_iter().take(MOST).collect()))
    }
}

fn inside(area: Rect, bounds: Rect) -> bool {
    let end = |at: i32, length: i32| i64::from(at) + i64::from(length);
    area.width > 0
        && area.height > 0
        && area.x >= bounds.x
        && area.y >= bounds.y
        && end(area.x, area.width) <= end(bounds.x, bounds.width)
        && end(area.y, area.height) <= end(bounds.y, bounds.height)
}

impl Last {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn remember(&mut self, display: &str, area: Rect) {
        self.0.retain(|spot| !spot.display.is_empty() && spot.display != display);
        self.0.insert(0, Spot { display: display.to_owned(), area });
        self.0.truncate(MOST);
    }

    pub fn newest(&self) -> Option<Rect> {
        self.0.first().map(|spot| spot.area)
    }

    pub fn on(&self, displays: &[Display]) -> Option<Rect> {
        let fits = |spot: &&Spot| {
            displays.iter().any(|display| (spot.display.is_empty() || spot.display == display.id) && inside(spot.area, display.bounds))
        };
        self.0.iter().find(fits).map(|spot| spot.area)
    }
}
