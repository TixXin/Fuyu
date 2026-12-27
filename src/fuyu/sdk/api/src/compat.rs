use serde::{Deserialize, Deserializer, de::{DeserializeOwned, Error}};
use serde_json::Value;

/// 读缓存和查询结果。数组本身必须合法，只有出错的项会被跳过。
pub fn read_items<'de, D, T>(de: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    Vec::<Value>::deserialize(de).map(|items| {
        items.into_iter().filter_map(|item| serde_json::from_value(item).ok()).collect()
    })
}

/// 只接收新分支。已知分支里的字段错误仍然要报给调用方。
pub fn unknown_variant<'de, D: Deserializer<'de>>(de: D, known: &[&str]) -> Result<Value, D::Error> {
    let raw = Value::deserialize(de)?;
    let tag = match &raw {
        Value::String(tag) => Some(tag),
        Value::Object(fields) if fields.len() == 1 => fields.keys().next(),
        _ => None,
    };
    if tag.is_none_or(|name| name.is_empty() || known.contains(&name.as_str())) {
        return Err(D::Error::custom("invalid variant"));
    }
    Ok(raw)
}

/// 不认识的附加段。required 为 true 表示必须理解，不能跳过。
pub fn extension<'de, D: Deserializer<'de>>(de: D, known: &[&str]) -> Result<Value, D::Error> {
    let raw = Value::deserialize(de)?;
    let kind = raw.get("type").and_then(Value::as_str).ok_or_else(|| D::Error::custom("missing part type"))?;
    if kind.is_empty() || known.contains(&kind) || raw.get("required").is_some_and(|v| v != false) {
        return Err(D::Error::custom("invalid or required part"));
    }
    Ok(raw)
}

/// 只用于独立的列表项。按位置对应请求的答复必须整体解码。
pub fn decode_items<T: DeserializeOwned>(bytes: &[u8]) -> Result<Vec<T>, crate::Failure> {
    let items = serde_json::from_slice::<Vec<&serde_json::value::RawValue>>(bytes)
        .map_err(|err| crate::Failure::new(crate::Failure::BAD_RESULT, err.to_string()))?;
    Ok(items.into_iter().filter_map(|raw| serde_json::from_str(raw.get()).ok()).collect())
}
