use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

#[derive(Debug, PartialEq)]
pub struct Mended<T> {
    pub value: T,
    pub odd: Vec<String>,
}

fn at(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.to_owned()
    } else {
        format!("{path}.{key}")
    }
}

fn lay(
    base: &mut Value,
    over: &Value,
    path: &str,
    odd: &mut Vec<String>,
    fits: &dyn Fn(&Value) -> bool,
) {
    let Value::Object(over) = over else {
        return odd.push(path.to_owned());
    };
    if !base.is_object() {
        return odd.push(path.to_owned());
    }
    for (key, value) in over {
        let mut tried = base.clone();
        tried[key] = value.clone();
        if fits(&tried) {
            *base = tried;
            continue;
        }
        let path = at(path, key);
        let Some(mut usual) = base.get(key).cloned() else {
            odd.push(path);
            continue;
        };
        lay(&mut usual, value, &path, odd, &|inner| {
            let mut whole = base.clone();
            whole[key] = inner.clone();
            fits(&whole)
        });
        base[key] = usual;
    }
}

pub fn mend<T: Default + Serialize + DeserializeOwned>(kept: &Value) -> Mended<T> {
    let mut odd = Vec::new();
    if let Ok(value) = T::deserialize(kept) {
        return Mended { value, odd };
    }
    let mut base = serde_json::to_value(T::default()).unwrap_or_default();
    lay(&mut base, kept, "", &mut odd, &|tried| {
        T::deserialize(tried).is_ok()
    });
    let value = T::deserialize(&base).unwrap_or_default();
    Mended { value, odd }
}

fn weave(was: &Value, known: &Value, now: &Value, path: &str, odd: &[String]) -> (Value, bool) {
    if known == now {
        return (was.clone(), false);
    }
    let (Value::Object(was), Value::Object(known), Value::Object(now)) = (was, known, now) else {
        return (now.clone(), odd.iter().any(|one| one == path));
    };
    let mut woven = now.clone();
    let mut lost = false;
    for (key, was) in was {
        let path = at(path, key);
        match (known.get(key), now.get(key)) {
            (Some(known), Some(now)) => {
                let (value, gone) = weave(was, known, now, &path, odd);
                woven.insert(key.clone(), value);
                lost |= gone;
            }
            (None, None) => drop(woven.insert(key.clone(), was.clone())),
            (Some(_), None) => {}
            (None, Some(_)) => lost |= odd.contains(&path),
        }
    }
    (Value::Object(woven), lost)
}

pub fn write_over<T>(was: &Value, now: &Value) -> (Value, bool)
where
    T: Default + Serialize + DeserializeOwned,
{
    let Mended { value, odd } = mend::<T>(was);
    let known = serde_json::to_value(value).unwrap_or_default();
    let (woven, lost) = weave(was, &known, now, "", &odd);
    let reads = serde_json::to_value(mend::<T>(&woven).value);
    if reads.is_ok_and(|reads| reads == *now) {
        (woven, lost)
    } else {
        (now.clone(), true)
    }
}
