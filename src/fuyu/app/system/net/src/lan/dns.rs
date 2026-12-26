use std::net::Ipv4Addr;

pub const GROUP: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 251);
pub const PORT: u16 = 5353;

const ENUMERATION: &str = "_services._dns-sd._udp.local";
const IN: u16 = 1;
const FLUSH: u16 = 0x8000;
const MOST_JUMPS: usize = 32;
const MOST_QUESTIONS: u16 = 64;
const TTL: u32 = 120;
const LONG_TTL: u32 = TTL * 37;

pub const A: u16 = 1;
pub const PTR: u16 = 12;
pub const TXT: u16 = 16;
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

fn name_at(packet: &[u8], start: usize) -> Option<(String, usize)> {
    let mut labels: Vec<String> = Vec::new();
    let (mut at, mut end, mut jumps) = (start, None, 0);
    let mut length = 0;
    loop {
        let size = usize::from(*packet.get(at)?);
        match size & 0xc0 {
            0 if size == 0 => return Some((labels.join("."), end.unwrap_or(at + 1))),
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
