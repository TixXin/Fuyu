use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::Value;

use crate::Failure;

mod wire;

#[cfg(test)]
mod tests;

/// 一份交接文件最多 256 KiB，按 UTF-8 字节计。
pub const MAX_BYTES: usize = 256 << 10;
/// 一次最多交接的记录数。
pub const MAX_RECORDS: usize = 1024;

const FORMAT: u32 = 1;
const MAX_FIELDS: usize = 32;

/// 正文只收简单字段。大编号和精确小数请用文字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Kind {
    /// 非空文字，最多 4096 字节。
    Text,
    /// 布尔值。
    Boolean,
    /// 绝对值不超过 2^53 − 1 的整数。
    Integer,
}

/// 两位作者约好的一个版本。只列业务字段，不列登录信息、凭据、路径或临时句柄。
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct Schema<'a> {
    /// 带版本号的服务名，例如 todos/v1。
    pub service: &'a str,
    /// 此服务交接数据的版本，从 1 开始。
    pub data_version: u32,
    /// 每条记录必须恰好有这些字段。
    pub fields: &'a [(&'a str, Kind)],
}

impl<'a> Schema<'a> {
    /// 每个接受的版本各列一份。
    pub const fn new(service: &'a str, data_version: u32, fields: &'a [(&'a str, Kind)]) -> Self {
        Self { service, data_version, fields }
    }
}

/// 一条可交接的业务记录。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Record {
    /// 双方原样保留的稳定键。不要用行号或插件内的临时编号。
    pub key: String,
    /// 按约定逐字段构造的 JSON 对象。
    pub body: Value,
}

impl Record {
    /// 从自己的数据里挑出愿意交给别人的部分。
    pub fn new(key: impl Into<String>, body: Value) -> Self {
        Self { key: key.into(), body }
    }
}

/// 整份通过校验的交接文件。来源是文件自报的，只供展示。
#[derive(Debug)]
#[non_exhaustive]
pub struct Transfer {
    pub format: u32,
    pub service: String,
    pub data_version: u32,
    pub source: String,
    pub records: Vec<Record>,
}

/// 只预览，不改本地数据。确认前请确保本地数据没有变。
#[derive(Debug)]
#[non_exhaustive]
pub struct Preview {
    pub service: String,
    pub data_version: u32,
    pub source: String,
    /// 本地没有的键数，包含因冲突暂时不能导入的记录。
    pub new_count: usize,
    /// 键和正文都相同的记录数。
    pub unchanged: usize,
    /// 键相同但正文不同，按文件中的顺序列出。
    pub conflicts: Vec<String>,
    /// 有任何冲突就为空。无冲突时也要等用户确认才能合入。
    pub additions: Vec<Record>,
}

fn invalid() -> Failure {
    Failure::new(Failure::BAD_PARAMS, "invalid transfer")
}

fn unsupported() -> Failure {
    Failure::new(Failure::UNSUPPORTED, "unsupported transfer format, service or data version")
}

fn too_large() -> Failure {
    Failure::new(Failure::TOO_LARGE, "transfer exceeds size or record limit")
}

fn name(part: &str) -> bool {
    part.len() <= 64
        && part.starts_with(|c: char| c.is_ascii_alphanumeric())
        && !part.ends_with('.')
        && part.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-_.".contains(&b))
}

fn check_source(source: &str) -> Result<(), Failure> {
    if source.strip_prefix('@').and_then(|s| s.split_once('/')).is_some_and(|(a, b)| name(a) && name(b)) {
        Ok(())
    } else {
        Err(invalid())
    }
}

fn check_schema(schema: &Schema<'_>) -> Result<(), Failure> {
    let (service, version) = schema.service.split_once("/v").ok_or_else(invalid)?;
    if !name(service) || version.is_empty() || version.len() > 9 || version.starts_with('0')
        || !version.bytes().all(|b| b.is_ascii_digit()) || schema.data_version == 0
        || !(1..=MAX_FIELDS).contains(&schema.fields.len())
    {
        return Err(invalid());
    }
    let mut seen = BTreeSet::new();
    for &(key, _) in schema.fields {
        if key.len() > 64 || !key.starts_with(|c: char| c.is_ascii_alphabetic())
            || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') || !seen.insert(key)
        {
            return Err(invalid());
        }
    }
    Ok(())
}

fn check_records<'a>(schema: &Schema<'_>, records: &'a [Record]) -> Result<BTreeMap<&'a str, &'a Value>, Failure> {
    if records.len() > MAX_RECORDS {
        return Err(too_large());
    }
    let mut index = BTreeMap::new();
    let mut bytes = 0;
    for record in records {
        let key = record.key.as_str();
        let body = record.body.as_object().ok_or_else(invalid)?;
        if key.len() > 256 || key.trim().is_empty() || key.chars().any(char::is_control)
            || index.insert(key, &record.body).is_some() || body.len() != schema.fields.len()
        {
            return Err(invalid());
        }
        bytes += key.len();
        for &(field, kind) in schema.fields {
            let value = body.get(field).ok_or_else(invalid)?;
            bytes += field.len();
            let valid = match kind {
                Kind::Text => {
                    let s = value.as_str().ok_or_else(invalid)?;
                    bytes += s.len();
                    s.len() <= 4096 && !s.trim().is_empty() && !s.contains('\0')
                }
                Kind::Boolean => value.is_boolean(),
                Kind::Integer => value.as_i64().is_some_and(|n| n.unsigned_abs() < 1 << 53),
            };
            if !valid {
                return Err(invalid());
            }
        }
        if bytes > MAX_BYTES {
            return Err(too_large());
        }
    }
    Ok(index)
}

/// 校验后生成 UTF-8 JSON。只交出按字段构造的记录，不传整个插件状态。
pub fn encode(schema: &Schema<'_>, source: &str, records: &[Record]) -> Result<Vec<u8>, Failure> {
    check_schema(schema)?;
    check_source(source)?;
    check_records(schema, records)?;
    let bytes = wire::write(schema, source, records)?;
    if bytes.len() > MAX_BYTES {
        return Err(too_large());
    }
    Ok(bytes)
}

fn read<'a>(bytes: &[u8], supported: &'a [Schema<'a>]) -> Result<(Transfer, &'a Schema<'a>), Failure> {
    if bytes.len() > MAX_BYTES {
        return Err(too_large());
    }
    let file = wire::read(bytes)?;
    check_source(&file.source)?;
    let mut matching = supported.iter().filter(|s| s.service == file.service && s.data_version == file.data_version);
    let schema = matching.next().ok_or_else(unsupported)?;
    if matching.next().is_some() {
        return Err(invalid());
    }
    check_schema(schema)?;
    check_records(schema, &file.records)?;
    Ok((file, schema))
}

/// 只接收明确支持的服务和数据版本。不要求原插件在线或来源与自己相同。
pub fn decode(bytes: &[u8], supported: &[Schema<'_>]) -> Result<Transfer, Failure> {
    read(bytes, supported).map(|(file, _)| file)
}

/// 校验整份文件和本地交出的字段，按稳定键比较。业务规则和最终提交由导入方处理。
pub fn preview(bytes: &[u8], supported: &[Schema<'_>], current: &[Record]) -> Result<Preview, Failure> {
    let (file, schema) = read(bytes, supported)?;
    let index = check_records(schema, current)?;
    let mut additions = Vec::new();
    let mut conflicts = Vec::new();
    let mut unchanged = 0;
    for record in file.records {
        match index.get(record.key.as_str()) {
            None => additions.push(record),
            Some(&body) if body == &record.body => unchanged += 1,
            Some(_) => conflicts.push(record.key),
        }
    }
    let new_count = additions.len();
    if !conflicts.is_empty() {
        additions.clear();
    }
    Ok(Preview {
        service: file.service,
        data_version: file.data_version,
        source: file.source,
        new_count,
        unchanged,
        conflicts,
        additions,
    })
}
