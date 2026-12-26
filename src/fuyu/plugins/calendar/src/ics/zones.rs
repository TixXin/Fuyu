use std::collections::HashMap;

use super::property::{Property, moment};
use crate::zone::{Observance, Yearly, Zone};

#[derive(Default)]
struct Building {
    start: Option<i64>,
    from: Option<i32>,
    to: Option<i32>,
    rule: String,
    dates: Vec<i64>,
}

#[derive(Default)]
pub struct Collected {
    name: Option<String>,
    observance: Option<Building>,
    observances: Vec<Observance>,
    inside: bool,
    zones: HashMap<String, Zone>,
}

fn offset(written: &str) -> Option<i32> {
    let written = written.trim();
    let (sign, digits) = match written.strip_prefix('-') {
        Some(digits) => (-1, digits),
        None => (1, written.strip_prefix('+').unwrap_or(written)),
    };
    let hours: i32 = digits.get(0..2)?.parse().ok()?;
    let minutes: i32 = digits.get(2..4)?.parse().ok()?;
    Some(sign * (hours * 60 + minutes))
}

fn yearly(rule: &str, start: i64) -> (Option<Yearly>, Option<i64>) {
    let mut month = None;
    let mut day = None;
    let mut month_day = None;
    let mut until = None;
    let mut every_year = false;
    for part in rule.to_ascii_uppercase().split(';') {
        match part.split_once('=') {
            Some(("FREQ", value)) => every_year = value == "YEARLY",
            Some(("BYMONTH", value)) => month = value.parse::<u32>().ok().filter(|month| (1..=12).contains(month)),
            Some(("BYMONTHDAY", value)) => month_day = value.split(',').next().and_then(|one| one.parse::<u32>().ok()),
            Some(("BYDAY", value)) => day = Some(value.to_owned()),
            Some(("UNTIL", value)) => until = moment(value).map(|(at, ..)| at),
            _ => {}
        }
    }
    if !every_year {
        return (None, None);
    }
    let (_, started_month, started_day) = crate::civil::civil_from_days(crate::civil::day_of(start));
    let month = month.unwrap_or(started_month);
    let by_weekday = day.and_then(|day| {
        let split = day.len().checked_sub(2)?;
        let weekday = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"].iter().position(|name| Some(*name) == day.get(split..))?;
        let ordinal: i64 = day.get(..split)?.parse().ok()?;
        Some(Yearly::Weekday { month, ordinal, weekday: weekday as u32 })
    });
    (Some(by_weekday.unwrap_or(Yearly::Date { month, day: month_day.unwrap_or(started_day) })), until)
}

impl Collected {
    pub fn begin(&mut self, component: &str) {
        match component {
            "VTIMEZONE" => {
                self.inside = true;
                self.name = None;
                self.observances.clear();
            }
            "STANDARD" | "DAYLIGHT" if self.inside => self.observance = Some(Building::default()),
            _ => {}
        }
    }

    pub fn field(&mut self, property: &Property) {
        if !self.inside {
            return;
        }
        let value = property.value.trim();
        let Some(building) = self.observance.as_mut() else {
            if property.name == "TZID" {
                self.name = Some(value.to_owned());
            }
            return;
        };
        match property.name.as_str() {
            "DTSTART" => building.start = moment(value).map(|(at, ..)| at),
            "TZOFFSETFROM" => building.from = offset(value),
            "TZOFFSETTO" => building.to = offset(value),
            "RRULE" => building.rule = value.to_owned(),
            "RDATE" => building.dates.extend(value.split(',').filter_map(|one| moment(one).map(|(at, ..)| at)).take(200)),
            _ => {}
        }
    }

    pub fn end(&mut self, component: &str) {
        match component {
            "STANDARD" | "DAYLIGHT" => {
                let Some(building) = self.observance.take() else { return };
                let (Some(start), Some(to)) = (building.start, building.to) else { return };
                if self.observances.len() < 200 {
                    let (yearly, until) = yearly(&building.rule, start);
                    self.observances.push(Observance { start, from: building.from.unwrap_or(to), to, yearly, until, dates: building.dates });
                }
            }
            "VTIMEZONE" => {
                self.inside = false;
                if let Some(name) = self.name.take()
                    && !self.observances.is_empty()
                    && self.zones.len() < 100
                {
                    self.zones.insert(name, Zone::Rules(std::mem::take(&mut self.observances)));
                }
            }
            _ => {}
        }
    }

    pub fn finish(&mut self) -> HashMap<String, Zone> {
        std::mem::take(&mut self.zones)
    }
}
