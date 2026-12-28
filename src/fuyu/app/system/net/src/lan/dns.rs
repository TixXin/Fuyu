use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

pub const GROUP: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 251);
pub const PORT: u16 = 5353;

const ENUMERATION: &str = "_services._dns-sd._udp.local";
const IN: u16 = 1;
const FLUSH: u16 = 0x8000;
const MOST_JUMPS: usize = 32;
const MOST_QUESTIONS: u16 = 64;
const MOST_RECORDS: usize = 256;
const MOST_TXT_ITEMS: usize = 64;
const TTL: u32 = 120;
const LONG_TTL: u32 = TTL * 37;

pub const A: u16 = 1;
pub const PTR: u16 = 12;
pub const TXT: u16 = 16;
pub const AAAA: u16 = 28;
pub const SRV: u16 = 33;
pub const ANY: u16 = 255;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub name: String,
    pub kind: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    pub id: u16,
    pub questions: Vec<Question>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Data {
    Points(String),
    Place { port: u16, target: String },
    Texts(Vec<String>),
    Address(Ipv4Addr),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    name: String,
    ttl: u32,
    flush: bool,
    data: Data,
}

impl Record {
    fn kind(&self) -> u16 {
        match self.data {
            Data::Points(_) => PTR,
            Data::Place { .. } => SRV,
            Data::Texts(_) => TXT,
            Data::Address(_) => A,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Service {
    pub kind: String,
    pub instance: String,
    pub host: String,
    pub port: u16,
    pub txt: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reply {
    pub answers: Vec<Record>,
    pub additionals: Vec<Record>,
}

impl Service {
    fn records(&self, addresses: &[Ipv4Addr]) -> [Vec<Record>; 5] {
        let kind = format!("{}.local", self.kind);
        let name = format!("{}.{kind}", self.instance);
        let one = |name: &str, ttl, flush, data| Record {
            name: name.to_owned(),
            ttl,
            flush,
            data,
        };
        let place = Data::Place {
            port: self.port,
            target: self.host.clone(),
        };
        let texts = Data::Texts(self.txt.clone());
        let at = addresses.iter().copied();
        [
            vec![one(
                ENUMERATION,
                LONG_TTL,
                false,
                Data::Points(kind.clone()),
            )],
            vec![one(&kind, LONG_TTL, false, Data::Points(name.clone()))],
            vec![one(&name, TTL, true, place)],
            vec![one(&name, LONG_TTL, true, texts)],
            at.map(|address| one(&self.host, TTL, true, Data::Address(address)))
                .collect(),
        ]
    }

    pub fn whole(&self, addresses: &[Ipv4Addr]) -> Reply {
        let [_, pointer, place, texts, at] = self.records(addresses);
        Reply {
            answers: [pointer, place, texts, at].concat(),
            additionals: Vec::new(),
        }
    }

    pub fn reply(&self, questions: &[Question], addresses: &[Ipv4Addr]) -> Option<Reply> {
        let [all, pointer, place, texts, at] = self.records(addresses);
        let mut answers: Vec<Record> = Vec::new();
        for question in questions {
            for record in [&all, &pointer, &place, &texts, &at].into_iter().flatten() {
                let asked = question.name.eq_ignore_ascii_case(&record.name)
                    && (question.kind == record.kind() || question.kind == ANY);
                if asked && !answers.contains(record) {
                    answers.push(record.clone());
                }
            }
        }
        if answers.is_empty() {
            return None;
        }
        let listed = answers.contains(&pointer[0]);
        let mut extra = Vec::new();
        if listed {
            extra.extend([place[0].clone(), texts[0].clone()]);
        }
        if listed || answers.contains(&place[0]) {
            extra.extend(at);
        }
        extra.retain(|record| !answers.contains(record));
        Some(Reply {
            answers,
            additionals: extra,
        })
    }
}

impl Reply {
    #[must_use]
    pub fn with_ttl(mut self, ttl: u32) -> Self {
        let all = self.answers.iter_mut().chain(&mut self.additionals);
        all.for_each(|record| record.ttl = ttl);
        self
    }

    pub fn bytes(&self, to: Option<&Query>) -> Vec<u8> {
        let count = |length: usize| u16::try_from(length).unwrap_or(u16::MAX);
        let questions = to.map_or(&[][..], |query| &query.questions);
        let mut out = Vec::new();
        for word in [
            to.map_or(0, |query| query.id),
            0x8400,
            count(questions.len()),
            count(self.answers.len()),
            0,
            count(self.additionals.len()),
        ] {
            put(&mut out, word);
        }
        for question in questions {
            put_name(&mut out, &question.name);
            put(&mut out, question.kind);
            put(&mut out, IN);
        }
        for record in self.answers.iter().chain(&self.additionals) {
            put_record(&mut out, record);
        }
        out
    }
}

fn put(out: &mut Vec<u8>, word: u16) {
    out.extend(word.to_be_bytes());
}

fn put_name(out: &mut Vec<u8>, name: &str) {
    for label in name.split('.').filter(|label| !label.is_empty()) {
        put_text(out, label, 63);
    }
    out.push(0);
}

fn put_text(out: &mut Vec<u8>, text: &str, most: usize) {
    let bytes = &text.as_bytes()[..text.len().min(most)];
    out.push(bytes.len() as u8);
    out.extend(bytes);
}

fn put_record(out: &mut Vec<u8>, record: &Record) {
    let mut data = Vec::new();
    match &record.data {
        Data::Points(name) => put_name(&mut data, name),
        Data::Place { port, target } => {
            for word in [0, 0, *port] {
                put(&mut data, word);
            }
            put_name(&mut data, target);
        }
        Data::Texts(texts) if texts.is_empty() => data.push(0),
        Data::Texts(texts) => {
            for text in texts {
                put_text(&mut data, text, 255);
            }
        }
        Data::Address(address) => data.extend(address.octets()),
    }
    put_name(out, &record.name);
    put(out, record.kind());
    put(out, if record.flush { IN | FLUSH } else { IN });
    out.extend(record.ttl.to_be_bytes());
    put(out, u16::try_from(data.len()).unwrap_or(u16::MAX));
    out.extend(data);
}

fn word(packet: &[u8], at: usize) -> Option<u16> {
    let bytes = packet.get(at..at + 2)?;
    Some(u16::from_be_bytes([bytes[0], bytes[1]]))
}

pub fn labels_at(packet: &[u8], start: usize) -> Option<(Vec<String>, usize)> {
    let mut labels: Vec<String> = Vec::new();
    let (mut at, mut end, mut jumps) = (start, None, 0);
    let mut length = 0;
    loop {
        let size = usize::from(*packet.get(at)?);
        match size & 0xc0 {
            0 if size == 0 => return Some((labels, end.unwrap_or(at + 1))),
            0 => {
                let label = packet.get(at + 1..at + 1 + size)?;
                length += size + 1;
                if length > 255 {
                    return None;
                }
                labels.push(String::from_utf8_lossy(label).into_owned());
                at += 1 + size;
            }
            0xc0 => {
                jumps += 1;
                if jumps > MOST_JUMPS {
                    return None;
                }
                end = end.or(Some(at + 2));
                at = usize::from(word(packet, at)? & 0x3fff);
            }
            _ => return None,
        }
    }
}

fn name_at(packet: &[u8], start: usize) -> Option<(String, usize)> {
    let (labels, end) = labels_at(packet, start)?;
    Some((labels.join("."), end))
}

pub fn read_query(packet: &[u8]) -> Option<Query> {
    let [id, flags, count] = [0, 2, 4].map(|at| word(packet, at));
    let count = count?;
    if packet.len() < 12 || flags? & 0x8000 != 0 || count == 0 || count > MOST_QUESTIONS {
        return None;
    }
    let mut at = 12;
    let mut questions = Vec::new();
    for _ in 0..count {
        let (name, end) = name_at(packet, at)?;
        let kind = word(packet, end)?;
        word(packet, end + 2)?;
        questions.push(Question { name, kind });
        at = end + 4;
    }
    Some(Query { id: id?, questions })
}

pub fn is_service(kind: &str) -> bool {
    let Some((name, protocol)) = kind.split_once('.') else {
        return false;
    };
    let name = name.strip_prefix('_').unwrap_or("");
    matches!(protocol, "_tcp" | "_udp")
        && (1..=15).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

pub fn is_label(name: &str) -> bool {
    (1..=63).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowseTarget {
    pub query: Vec<String>,
    pub base: [String; 3],
    pub subtype: bool,
}

impl BrowseTarget {
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim().strip_suffix('.').unwrap_or_else(|| raw.trim());
        let without_local = match trimmed.rsplit_once('.') {
            Some((before, last)) if last.eq_ignore_ascii_case("local") => before,
            _ => trimmed,
        };
        let parts: Vec<&str> = without_local.split('.').collect();
        let (sub, service, proto) = match parts.as_slice() {
            [service, proto] => (None, *service, *proto),
            [sub, marker, service, proto] if marker.eq_ignore_ascii_case("_sub") => {
                let ok_sub = (1..=63).contains(&sub.len()) && sub.bytes().all(|b| b.is_ascii_graphic());
                if !ok_sub {
                    return None;
                }
                (Some(*sub), *service, *proto)
            }
            _ => return None,
        };
        let name = service.strip_prefix('_')?;
        let ok_name = (1..=63).contains(&name.len())
            && !name.starts_with('-')
            && !name.ends_with('-')
            && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        let proto_lower = proto.to_ascii_lowercase();
        if !ok_name || !matches!(proto_lower.as_str(), "_tcp" | "_udp") {
            return None;
        }
        let base = [service.to_owned(), proto_lower.clone(), "local".to_owned()];
        let query = match sub {
            Some(sub) => vec![
                sub.to_owned(),
                "_sub".to_owned(),
                service.to_owned(),
                proto_lower,
                "local".to_owned(),
            ],
            None => base.to_vec(),
        };
        Some(Self {
            query,
            base,
            subtype: sub.is_some(),
        })
    }

    pub fn is_query(&self, labels: &[String]) -> bool {
        labels.len() == self.query.len()
            && labels
                .iter()
                .zip(&self.query)
                .all(|(a, b)| a.eq_ignore_ascii_case(b))
    }

    pub fn instance_of<'a>(&self, labels: &'a [String]) -> Option<&'a str> {
        if labels.len() != 4 || labels[0].is_empty() {
            return None;
        }
        labels[1..]
            .iter()
            .zip(&self.base)
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
            .then_some(labels[0].as_str())
    }

    pub fn instance_labels(&self, instance: &str) -> Vec<String> {
        vec![
            instance.to_owned(),
            self.base[0].clone(),
            self.base[1].clone(),
            self.base[2].clone(),
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IncomingData {
    Ptr(Vec<String>),
    Srv { port: u16, target: Vec<String> },
    Txt(Vec<String>),
    Addr(IpAddr),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncomingRecord {
    pub name: Vec<String>,
    pub ttl: u32,
    pub flush: bool,
    pub data: IncomingData,
}

pub fn write_query(questions: &[(&[String], u16)]) -> Vec<u8> {
    let count = u16::try_from(questions.len()).unwrap_or(u16::MAX);
    let mut out = Vec::new();
    for word in [0, 0, count, 0, 0, 0] {
        put(&mut out, word);
    }
    for (labels, kind) in questions {
        for label in *labels {
            if !label.is_empty() {
                put_text(&mut out, label, 63);
            }
        }
        out.push(0);
        put(&mut out, *kind);
        put(&mut out, IN);
    }
    out
}

pub fn read_response(packet: &[u8]) -> Option<Vec<IncomingRecord>> {
    if packet.len() < 12 {
        return None;
    }
    let flags = word(packet, 2)?;
    if flags & 0x8000 == 0 || flags & 0x000f != 0 {
        return None;
    }
    let questions = usize::from(word(packet, 4)?);
    if questions > usize::from(MOST_QUESTIONS) {
        return None;
    }
    let answers = usize::from(word(packet, 6)?);
    let authorities = usize::from(word(packet, 8)?);
    let additionals = usize::from(word(packet, 10)?);
    let total = answers.saturating_add(authorities).saturating_add(additionals);
    if total == 0 || total > MOST_RECORDS {
        return None;
    }
    let mut at = 12;
    for _ in 0..questions {
        let (_, end) = labels_at(packet, at)?;
        at = end.checked_add(4)?;
        if at > packet.len() {
            return None;
        }
    }
    let mut records = Vec::new();
    for _ in 0..total {
        let (name, end) = labels_at(packet, at)?;
        let header = packet.get(end..end + 10)?;
        let kind = u16::from_be_bytes([header[0], header[1]]);
        let raw_class = u16::from_be_bytes([header[2], header[3]]);
        let ttl = u32::from_be_bytes([header[4], header[5], header[6], header[7]]);
        let rdlen = usize::from(u16::from_be_bytes([header[8], header[9]]));
        let rdata_start = end + 10;
        let rdata_end = rdata_start.checked_add(rdlen)?;
        let rdata = packet.get(rdata_start..rdata_end)?;
        at = rdata_end;
        if raw_class & 0x7fff != IN {
            continue;
        }
        let flush = raw_class & FLUSH != 0;
        let parsed = parse_rdata(packet, kind, rdata_start, rdata_end, rdata);
        if let Some(data) = parsed {
            records.push(IncomingRecord {
                name,
                ttl,
                flush,
                data,
            });
        }
    }
    Some(records)
}

fn parse_rdata(
    packet: &[u8],
    kind: u16,
    rdata_start: usize,
    rdata_end: usize,
    rdata: &[u8],
) -> Option<IncomingData> {
    match kind {
        PTR => labels_at(packet, rdata_start)
            .filter(|(_, stop)| *stop <= rdata_end)
            .map(|(target, _)| IncomingData::Ptr(target)),
        SRV if rdata.len() >= 6 => {
            let port = u16::from_be_bytes([rdata[4], rdata[5]]);
            labels_at(packet, rdata_start + 6)
                .filter(|(_, stop)| *stop <= rdata_end)
                .map(|(target, _)| IncomingData::Srv { port, target })
        }
        TXT => parse_txt(rdata).map(IncomingData::Txt),
        A if rdata.len() == 4 => Some(IncomingData::Addr(IpAddr::V4(Ipv4Addr::new(
            rdata[0], rdata[1], rdata[2], rdata[3],
        )))),
        AAAA if rdata.len() == 16 => {
            let octets: [u8; 16] = rdata.try_into().ok()?;
            Some(IncomingData::Addr(IpAddr::V6(Ipv6Addr::from(octets))))
        }
        _ => None,
    }
}

fn parse_txt(rdata: &[u8]) -> Option<Vec<String>> {
    let mut texts = Vec::new();
    let mut at = 0;
    while at < rdata.len() {
        let len = usize::from(*rdata.get(at)?);
        at += 1;
        let chunk = rdata.get(at..at + len)?;
        at += len;
        if len > 0 && texts.len() < MOST_TXT_ITEMS {
            texts.push(String::from_utf8_lossy(chunk).into_owned());
        }
    }
    Some(texts)
}
