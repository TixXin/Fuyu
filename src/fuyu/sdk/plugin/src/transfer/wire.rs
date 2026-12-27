use std::{collections::BTreeMap, fmt};

use serde::{Deserialize, Deserializer, Serialize, de::{Error, MapAccess, Visitor}};
use serde_json::{Map, Value, value::RawValue};

use super::{FORMAT, Failure, MAX_FIELDS, MAX_RECORDS, Record, Schema, Transfer, invalid, too_large, unsupported};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct File<'a> {
    format: u32,
    service: &'a str,
    data_version: u32,
    source: &'a str,
    records: &'a [Record],
}

pub(super) fn write(schema: &Schema<'_>, source: &str, records: &[Record]) -> Result<Vec<u8>, Failure> {
    serde_json::to_vec(&File {
        format: FORMAT,
        service: schema.service,
        data_version: schema.data_version,
        source,
        records,
    }).map_err(|_| invalid())
}

struct Object<'a>(BTreeMap<String, &'a RawValue>);

impl<'de> Deserialize<'de> for Object<'de> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Fields;

        impl<'de> Visitor<'de> for Fields {
            type Value = Object<'de>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object with distinct fields")
            }

            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
                let mut fields = BTreeMap::new();
                while let Some((key, value)) = map.next_entry::<String, &'de RawValue>()? {
                    if fields.len() >= MAX_FIELDS || fields.insert(key, value).is_some() {
                        return Err(M::Error::custom("too many or duplicate fields"));
                    }
                }
                Ok(Object(fields))
            }
        }

        deserializer.deserialize_map(Fields)
    }
}

impl<'a> Object<'a> {
    fn field<T: Deserialize<'a>>(&mut self, key: &str) -> Result<T, Failure> {
        let raw = self.0.remove(key).ok_or_else(invalid)?;
        serde_json::from_str(raw.get()).map_err(|_| invalid())
    }

    fn finish(self) -> Result<(), Failure> {
        if self.0.is_empty() { Ok(()) } else { Err(invalid()) }
    }
}

fn record(raw: &RawValue) -> Result<Record, Failure> {
    let mut row: Object<'_> = serde_json::from_str(raw.get()).map_err(|_| invalid())?;
    let key: String = row.field("key")?;
    let fields: Object<'_> = row.field("body")?;
    row.finish()?;
    let mut body = Map::new();
    for (name, value) in fields.0 {
        let token = value.get();
        let scalar = match token.as_bytes().first().copied() {
            Some(b'"' | b't' | b'f') => serde_json::from_str(token).map_err(|_| invalid())?,
            Some(b'-' | b'0'..=b'9') if token != "-0" => {
                Value::from(token.parse::<i64>().map_err(|_| invalid())?)
            }
            _ => return Err(invalid()),
        };
        body.insert(name, scalar);
    }
    Ok(Record::new(key, Value::Object(body)))
}

pub(super) fn read(bytes: &[u8]) -> Result<Transfer, Failure> {
    let text = std::str::from_utf8(bytes).map_err(|_| invalid())?;
    let mut file: Object<'_> = serde_json::from_str(text).map_err(|_| invalid())?;
    let format: u32 = file.field("format")?;
    if format == 0 {
        return Err(invalid());
    }
    if format != FORMAT {
        return Err(unsupported());
    }
    let service = file.field("service")?;
    let data_version = file.field("dataVersion")?;
    if data_version == 0 {
        return Err(invalid());
    }
    let source = file.field("source")?;
    let rows: Vec<&RawValue> = file.field("records")?;
    file.finish()?;
    if rows.len() > MAX_RECORDS {
        return Err(too_large());
    }
    let records = rows.into_iter().map(record).collect::<Result<_, _>>()?;
    Ok(Transfer { format, service, data_version, source, records })
}
