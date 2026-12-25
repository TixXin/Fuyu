use crate::words::Lang;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Span {
    pub low: f64,
    pub high: f64,
}

impl Span {
    pub fn share(self, value: f64) -> f32 {
        ((value - self.low) / (self.high - self.low)).clamp(0.0, 1.0) as f32
    }
}

fn step(rough: f64) -> f64 {
    let ten = 10_f64.powf(rough.log10().floor());
    [1.0, 2.0, 2.5, 5.0, 10.0].into_iter().map(|part| part * ten).find(|step| *step >= rough * 0.999_999).unwrap_or(ten * 10.0)
}

pub(super) const FARTHEST: f64 = 1e300;

pub(super) fn axis(low: f64, high: f64, fixed: (Option<f64>, Option<f64>), most: usize) -> (Span, Vec<f64>) {
    let within = |value: f64| value.clamp(-FARTHEST, FARTHEST);
    let fixed = (fixed.0.map(within), fixed.1.map(within).filter(|high| fixed.0.is_none_or(|low| within(low) < *high)));
    let (mut low, mut high) = (fixed.0.unwrap_or(within(low)), fixed.1.unwrap_or(within(high)));
    if high - low <= f64::EPSILON * high.abs().max(low.abs()).max(1.0) {
        if fixed.0.is_none() && fixed.1.is_some() {
            low = if high > 0.0 { 0.0 } else { high - high.abs().max(1.0) };
        } else if low > 0.0 && fixed.0.is_none() {
            low = 0.0;
        } else if high < 0.0 && fixed.0.is_none() {
            high = 0.0;
        } else {
            high = low + low.abs().max(1.0);
        }
    }
    let step = step((high - low) / most.max(1) as f64);
    let (first, last) = ((low / step + 1e-9).floor(), (high / step - 1e-9).ceil());
    let span = Span { low: fixed.0.unwrap_or(first * step), high: fixed.1.unwrap_or(last * step) };
    let slack = step * 1e-6;
    let ticks = (first as i64..=last as i64).map(|at| at as f64 * step).filter(|tick| *tick >= span.low - slack && *tick <= span.high + slack).collect();
    (Span { high: span.high.max(span.low + f64::MIN_POSITIVE), ..span }, ticks)
}

pub(super) fn thin(values: &[Option<f64>], columns: usize) -> Vec<Vec<(usize, f64)>> {
    let mut runs = Vec::new();
    let mut run = Vec::new();
    let columns = columns.max(1);
    let many = values.len() > columns * 2;
    let buckets = if many { columns } else { values.len() };
    for bucket in 0..buckets {
        let (from, until) = (bucket * values.len() / buckets, (bucket + 1) * values.len() / buckets);
        let there = || (from..until).filter_map(|at| values[at].map(|value| (at, value)));
        let low = there().min_by(|one, two| one.1.total_cmp(&two.1));
        let high = there().max_by(|one, two| one.1.total_cmp(&two.1));
        match (low, high) {
            (Some(low), Some(high)) if low.0 == high.0 => run.push(low),
            (Some(low), Some(high)) => run.extend([low.min_by_place(high), low.max_by_place(high)]),
            _ if run.is_empty() => {}
            _ => runs.push(std::mem::take(&mut run)),
        }
    }
    if !run.is_empty() {
        runs.push(run);
    }
    runs
}

trait Place: Sized {
    fn min_by_place(self, other: Self) -> Self;
    fn max_by_place(self, other: Self) -> Self;
}

impl Place for (usize, f64) {
    fn min_by_place(self, other: Self) -> Self {
        if self.0 <= other.0 { self } else { other }
    }

    fn max_by_place(self, other: Self) -> Self {
        if self.0 > other.0 { self } else { other }
    }
}

pub(super) fn steps_of(values: &[f64]) -> [f64; 3] {
    let mut some: Vec<f64> = values.iter().copied().filter(|value| *value > 0.0).collect();
    some.sort_by(f64::total_cmp);
    let at = |share: f64| some.get(((some.len().max(1) - 1) as f64 * share).round() as usize).copied().unwrap_or(0.0);
    [at(0.25), at(0.5), at(0.75)]
}

pub(super) fn level_of(value: f64, steps: [f64; 3]) -> usize {
    if value <= 0.0 { 0 } else { 1 + steps.iter().filter(|step| value > **step).count() }
}

fn trimmed(value: f64, digits: usize) -> String {
    let text = format!("{value:.digits$}");
    let text = if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_owned() } else { text };
    if text == "-0" { "0".to_owned() } else { text }
}

fn grouped(text: &str) -> String {
    let (sign, rest) = text.strip_prefix('-').map_or(("", text), |rest| ("-", rest));
    let (whole, part) = rest.split_at(rest.find('.').unwrap_or(rest.len()));
    let mut made = String::from(sign);
    for (at, digit) in whole.chars().enumerate() {
        if at > 0 && (whole.len() - at).is_multiple_of(3) {
            made.push(',');
        }
        made.push(digit);
    }
    made + part
}

pub(super) fn figure(value: f64, digits: Option<u8>) -> String {
    let text = match digits {
        Some(digits) => format!("{value:.*}", usize::from(digits)),
        None => trimmed(value, match value.abs() {
            size if size >= 100.0 => 1,
            size if size >= 1.0 || size == 0.0 => 2,
            size => (1 - size.log10().floor() as i32).clamp(2, 6) as usize,
        }),
    };
    grouped(&text)
}

pub(super) fn short(value: f64, lang: Lang) -> String {
    let steps: &[(f64, &str)] = match lang {
        Lang::Zh => &[(1e12, "万亿"), (1e8, "亿"), (1e4, "万")],
        Lang::En => &[(1e12, "T"), (1e9, "B"), (1e6, "M"), (1e3, "K")],
    };
    match steps.iter().find(|(size, _)| value.abs() >= 1e4 && value.abs() >= *size) {
        Some((size, name)) => format!("{}{name}", trimmed(value / size, 1)),
        None => figure(value, None),
    }
}

pub(super) fn part(share: f64) -> String {
    let whole = share * 100.0;
    if whole > 0.0 && whole < 1.0 { "<1%".to_owned() } else { format!("{whole:.0}%") }
}
