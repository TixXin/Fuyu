use gpui::SharedString;

use super::{ChartKind, Series, scale::{figure, part, short}};
use crate::{calendar_month::Day, words::{Lang, Word}};

pub(super) struct Facts {
    pub name: SharedString,
    pub kind: ChartKind,
    pub series: Vec<Series>,
    pub labels: Vec<SharedString>,
    pub notes: Vec<SharedString>,
    pub first: Option<Day>,
    pub prefix: SharedString,
    pub unit: SharedString,
    pub digits: Option<u8>,
    pub summary: SharedString,
}

pub(super) struct Row {
    pub series: usize,
    pub name: SharedString,
    pub value: SharedString,
}

const TOLD: usize = 6;

impl Facts {
    pub fn new(name: SharedString, kind: ChartKind) -> Self {
        Self {
            name,
            kind,
            series: Vec::new(),
            labels: Vec::new(),
            notes: Vec::new(),
            first: None,
            prefix: SharedString::default(),
            unit: SharedString::default(),
            digits: None,
            summary: SharedString::default(),
        }
    }

    pub fn count(&self) -> usize {
        match self.kind {
            ChartKind::Share => self.series.len(),
            ChartKind::Heat => self.series.first().map_or(0, |one| one.values.len()),
            _ if self.series.iter().all(|one| one.values.iter().all(Option::is_none)) => 0,
            _ => self.series.iter().map(|one| one.values.len()).max().unwrap_or(0),
        }
    }

    pub fn days(&self) -> impl Iterator<Item = f64> + '_ {
        self.series.first().into_iter().flat_map(|one| one.values.iter().map(|value| value.unwrap_or(0.0)))
    }

    fn dressed(&self, text: &str) -> String {
        let (sign, size) = text.strip_prefix('-').map_or(("", text), |size| ("-", size));
        format!("{sign}{}{size}{}", self.prefix, self.unit)
    }

    pub fn figure(&self, value: f64) -> String {
        self.dressed(&figure(value, self.digits))
    }

    pub fn short(&self, value: f64, lang: Lang) -> SharedString {
        self.dressed(&short(value, lang)).into()
    }

    pub fn title(&self, at: usize, lang: Lang) -> SharedString {
        if self.kind == ChartKind::Share {
            return self.name.clone();
        }
        let label = self.labels.get(at).filter(|label| !label.is_empty()).cloned();
        label.or_else(|| Some(self.first?.plus(at as i64)?.said(lang).into())).unwrap_or_else(|| (at + 1).to_string().into())
    }

    pub fn rows(&self, at: usize, lang: Lang) -> Vec<Row> {
        if self.kind == ChartKind::Share {
            let total: f64 = self.series.iter().map(Series::sum).sum();
            return self.series.get(at).map(|one| Row { series: at, name: one.name.clone(), value: format!("{} · {}", self.figure(one.sum()), part(if total > 0.0 { one.sum() / total } else { 0.0 })).into() }).into_iter().collect();
        }
        let seen = if self.kind == ChartKind::Heat { 1 } else { self.series.len() };
        self.series
            .iter()
            .take(seen)
            .enumerate()
            .map(|(series, one)| {
                let value = one.values.get(at).copied().flatten();
                Row { series, name: one.name.clone(), value: value.map_or_else(|| Word::NoValue.shared(lang), |value| self.figure(value).into()) }
            })
            .collect()
    }

    pub fn reading(&self, at: usize, lang: Lang) -> SharedString {
        let (stop, between) = marks(lang);
        let rows = self.rows(at, lang);
        let named = self.series.len() > 1 || self.kind == ChartKind::Share;
        let mut words: Vec<String> = if self.kind == ChartKind::Share { Vec::new() } else { vec![self.title(at, lang).to_string()] };
        words.extend(rows.into_iter().map(|row| if named { format!("{}{between}{}", row.name, row.value) } else { row.value.to_string() }));
        words.extend(self.notes.get(at).filter(|note| !note.is_empty()).map(ToString::to_string));
        words.join(stop).into()
    }

    pub fn summed(&self, lang: Lang) -> String {
        if !self.summary.is_empty() {
            return self.summary.to_string();
        }
        let (stop, _) = marks(lang);
        match self.kind {
            _ if self.count() == 0 => Word::Nothing.text(lang).to_owned(),
            ChartKind::Share => (0..self.series.len()).map(|at| self.reading(at, lang).to_string()).collect::<Vec<_>>().join(stop),
            ChartKind::Heat => {
                let total: f64 = self.days().sum();
                let most = self.days().enumerate().max_by(|one, two| one.1.total_cmp(&two.1)).filter(|(_, value)| *value > 0.0);
                let most = most.map(|(at, value)| lang.most_on(&self.title(at, lang), &self.figure(value)));
                [Some(lang.in_all(&self.figure(total))), most].into_iter().flatten().collect::<Vec<_>>().join(stop)
            }
            _ => {
                let told = self.series.iter().take(TOLD).filter_map(|one| {
                    let there = || one.values.iter().flatten().copied();
                    let (last, low, high) = (there().last()?, there().fold(f64::INFINITY, f64::min), there().fold(f64::NEG_INFINITY, f64::max));
                    let words = lang.last_low_high(&self.figure(last), &self.figure(low), &self.figure(high));
                    Some(if self.series.len() > 1 { format!("{} {words}", one.name) } else { words })
                });
                told.collect::<Vec<_>>().join(if lang == Lang::Zh { "；" } else { "; " })
            }
        }
    }
}

fn marks(lang: Lang) -> (&'static str, &'static str) {
    match lang {
        Lang::Zh => ("，", " "),
        Lang::En => (", ", " "),
    }
}
