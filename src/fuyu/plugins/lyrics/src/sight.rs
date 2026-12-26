use fuyu_contracts_media::lyrics::Line;

const LONG_GAP_MS: u64 = 5_000;
const LAST_LINE_MS: u64 = 12_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Now {
    Before,
    Line(usize),
    Gap,
    Over,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sight {
    pub now: Now,
    pub next: Option<u64>,
}

pub fn at(lines: &[Line], position_ms: i64) -> Sight {
    let sung = |line: &&Line| !line.text.is_empty();
    let Some(first) = lines.iter().find(sung) else { return Sight { now: Now::Before, next: None } };
    let place = u64::try_from(position_ms).unwrap_or(0);
    if position_ms < 0 || place < first.from_ms {
        return Sight { now: Now::Before, next: Some(first.from_ms) };
    }
    let index = lines.partition_point(|line| line.from_ms <= place) - 1;
    let line = &lines[index];
    let after = lines.get(index + 1).map(|next| next.from_ms);
    if line.text.is_empty() {
        let next = lines[index..].iter().find(sung).map(|line| line.from_ms);
        return Sight { now: if next.is_some() { Now::Gap } else { Now::Over }, next };
    }
    let quiet = match (line.until_ms.map(|until| until.max(line.from_ms)), after) {
        (Some(until), Some(after)) => Some(until).filter(|until| after.saturating_sub(*until) >= LONG_GAP_MS),
        (Some(until), None) => Some(until),
        (None, Some(_)) => None,
        (None, None) => Some(line.from_ms + LAST_LINE_MS),
    };
    match quiet {
        Some(until) if place >= until => Sight { now: if after.is_some() { Now::Gap } else { Now::Over }, next: after },
        _ => Sight { now: Now::Line(index), next: quiet.or(after) },
    }
}
