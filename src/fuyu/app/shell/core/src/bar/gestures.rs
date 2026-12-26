use serde::{Deserialize, Deserializer, Serialize, Serializer};

pub const WHEEL_GAP_MS: f64 = 220.0;
const WHEEL_LEAST: f64 = 4.0;
const COMMAND: &str = "command:";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Gesture {
    #[default]
    Nothing,
    Toggle,
    PlayPause,
    PreviousTrack,
    NextTrack,
    Search,
    Screenshot,
    VolumeUp,
    VolumeDown,
    Command {
        plugin: String,
        command: String,
    },
}

const NAMED: [(&str, Gesture); 9] = [
    ("none", Gesture::Nothing),
    ("toggle-expand", Gesture::Toggle),
    ("media-play-pause", Gesture::PlayPause),
    ("media-previous", Gesture::PreviousTrack),
    ("media-next", Gesture::NextTrack),
    ("open-search", Gesture::Search),
    ("screenshot", Gesture::Screenshot),
    ("volume-up", Gesture::VolumeUp),
    ("volume-down", Gesture::VolumeDown),
];

impl Gesture {
    pub fn from_name(name: &str) -> Self {
        if let Some((_, gesture)) = NAMED.iter().find(|(known, _)| *known == name) {
            return gesture.clone();
        }
        let split = name
            .strip_prefix(COMMAND)
            .and_then(|rest| rest.split_once(':'));
        match split.map(|(plugin, command)| (plugin.trim(), command.trim())) {
            Some((plugin, command)) if !plugin.is_empty() && !command.is_empty() => Self::Command {
                plugin: plugin.to_owned(),
                command: command.to_owned(),
            },
            _ => Self::Nothing,
        }
    }

    pub fn name(&self) -> String {
        if let Self::Command { plugin, command } = self {
            return format!("{COMMAND}{plugin}:{command}");
        }
        let named = NAMED.iter().find(|(_, gesture)| gesture == self);
        named.map_or_else(String::new, |(name, _)| (*name).to_owned())
    }
}

impl Serialize for Gesture {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&self.name())
    }
}

impl<'de> Deserialize<'de> for Gesture {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let given = Option::<String>::deserialize(from)?;
        Ok(given.map_or(Self::Nothing, |name| Self::from_name(&name)))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BarGestures {
    pub double_click: Gesture,
    pub middle_click: Gesture,
    pub wheel_up: Gesture,
    pub wheel_down: Gesture,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct WheelGesture {
    last: Option<f64>,
}

impl WheelGesture {
    pub fn turned<'a>(
        &mut self,
        down: f64,
        gestures: &'a BarGestures,
        now: f64,
    ) -> Option<&'a Gesture> {
        let small = !down.is_finite() || down.abs() < WHEEL_LEAST;
        if small || self.last.is_some_and(|last| now - last < WHEEL_GAP_MS) {
            return None;
        }
        self.last = Some(now);
        Some(if down < 0.0 {
            &gestures.wheel_up
        } else {
            &gestures.wheel_down
        })
    }

    pub fn reset(&mut self) {
        self.last = None;
    }
}
