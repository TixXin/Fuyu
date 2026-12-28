use serde_json::{Map, Value};

use super::{LookSettings, Material};
use crate::open::dim::Worn;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    #[default]
    Open,
    Peek,
    Closed,
}

pub const APART: [&str; 14] = [
    "shade", "accent_from_system", "accent", "base", "ink", "material", "opacity", "fade", "fade_start", "fade_end",
    "fade_floor", "fade_curve", "fade_toward", "fade_color",
];
const COLORS: [&str; 5] = ["shade", "accent_from_system", "accent", "base", "ink"];
const FADE: &str = "fade";

fn fields(look: &LookSettings) -> Map<String, Value> {
    match serde_json::to_value(look) {
        Ok(Value::Object(fields)) => fields,
        _ => Map::new(),
    }
}

impl LookSettings {
    fn apart(&self, side: Side) -> Option<&Map<String, Value>> {
        match side {
            Side::Open => None,
            Side::Peek => Some(&self.when_peek),
            Side::Closed => Some(&self.when_closed),
        }
    }

    pub fn on(&self, side: Side) -> Self {
        let mut own = self.clone();
        (own.when_closed, own.when_peek) = (Map::new(), Map::new());
        let Some(apart) = self.apart(side) else { return own };
        let mut all = fields(&own);
        if side == Side::Closed && !self.fade_bar {
            all.insert(FADE.into(), Value::Bool(false));
        }
        for (name, value) in apart {
            if APART.contains(&name.as_str()) {
                all.insert(name.clone(), value.clone());
            }
        }
        serde_json::from_value(Value::Object(all)).unwrap_or(own)
    }

    pub fn change(&mut self, side: Side, change: impl FnOnce(&mut Self)) {
        if side == Side::Open {
            change(self);
            return;
        }
        if side == Side::Closed && !self.fade_bar {
            self.when_closed.entry(FADE).or_insert(Value::Bool(false));
            self.fade_bar = true;
        }
        let mut own = self.on(side);
        change(&mut own);
        let (usual, own) = (fields(&self.on(Side::Open)), fields(&own));
        let apart: Map<_, _> = APART
            .iter()
            .filter(|name| usual.get(**name) != own.get(**name))
            .filter_map(|name| Some(((*name).to_owned(), own.get(*name)?.clone())))
            .collect();
        match side {
            Side::Peek => self.when_peek = apart,
            _ => self.when_closed = apart,
        }
    }

    pub fn follow(&mut self, side: Side, name: &str) {
        self.change(side, |_| {});
        match side {
            Side::Open => {}
            Side::Peek => drop(self.when_peek.remove(name)),
            Side::Closed => drop(self.when_closed.remove(name)),
        }
    }

    pub fn colored_apart(&self, side: Side) -> Option<Self> {
        self.apart(side)?.keys().any(|name| COLORS.contains(&name.as_str())).then(|| self.on(side))
    }

    pub(super) fn worn(&self) -> Worn {
        let solid = self.material() == Material::Solid;
        Worn {
            material: if self.fade && solid { Material::Frosted } else { self.material() },
            fade: self.fading(),
            ground: if solid { 1.0 } else { self.opacity },
        }
    }
}

#[cfg(test)]
mod tests;
