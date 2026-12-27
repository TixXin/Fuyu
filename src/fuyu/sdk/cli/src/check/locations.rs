use std::collections::BTreeMap;

use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use toml::Spanned;

#[derive(Default)]
pub(super) struct Locations(BTreeMap<String, Spanned<Locations>>);

impl Locations {
    pub(super) fn line(&self, source: &str, path: &str) -> usize {
        let mut at = self;
        let mut offset = 0;
        for key in path.split('.') {
            let Some(next) = at.0.get(key) else { break };
            offset = next.span().start;
            at = next.get_ref();
        }
        line_at(source, offset)
    }
}

pub(super) fn line_at(source: &str, offset: usize) -> usize {
    1 + source.as_bytes().iter().take(offset).filter(|byte| **byte == b'\n').count()
}

impl<'de> Deserialize<'de> for Locations {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(Positions)
    }
}

struct Positions;

impl<'de> Visitor<'de> for Positions {
    type Value = Locations;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("a TOML value")
    }

    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Locations, M::Error> {
        let mut fields = BTreeMap::new();
        while let Some((key, value)) = map.next_entry()? {
            fields.insert(key, value);
        }
        Ok(Locations(fields))
    }

    fn visit_seq<S: SeqAccess<'de>>(self, mut seq: S) -> Result<Locations, S::Error> {
        let mut entries = BTreeMap::new();
        while let Some(item) = seq.next_element()? {
            entries.insert(entries.len().to_string(), item);
        }
        Ok(Locations(entries))
    }

    fn visit_str<E>(self, _: &str) -> Result<Locations, E> {
        Ok(Locations::default())
    }

    fn visit_i64<E>(self, _: i64) -> Result<Locations, E> {
        Ok(Locations::default())
    }

    fn visit_u64<E>(self, _: u64) -> Result<Locations, E> {
        Ok(Locations::default())
    }

    fn visit_f64<E>(self, _: f64) -> Result<Locations, E> {
        Ok(Locations::default())
    }

    fn visit_bool<E>(self, _: bool) -> Result<Locations, E> {
        Ok(Locations::default())
    }
}
