pub const MINUTE_MS: i64 = 60_000;
pub const HOUR_MS: i64 = 3_600_000;
pub const DAY_MS: i64 = 86_400_000;

pub fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let year = i64::from(year) - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let shifted = (i64::from(month) + 9) % 12;
    let of_year = (153 * shifted + 2) / 5 + i64::from(day) - 1;
    let of_cycle = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    era * 146_097 + of_cycle - 719_468
}

pub fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let of_era = days.rem_euclid(146_097);
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * of_year + 2) / 153;
    let day = (of_year - (153 * shifted + 2) / 5 + 1) as u32;
    let month = if shifted < 10 { shifted + 3 } else { shifted - 9 } as u32;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year as i32, month, day)
}

pub fn weekday_mon0(day: i64) -> u32 {
    (day + 3).rem_euclid(7) as u32
}

pub fn weekday_sun0(day: i64) -> u32 {
    (day + 4).rem_euclid(7) as u32
}

pub fn month_len(year: i32, month: u32) -> u32 {
    let next = if month == 12 {
        days_from_civil(year + 1, 1, 1)
    } else {
        days_from_civil(year, month + 1, 1)
    };
    (next - days_from_civil(year, month, 1)) as u32
}

pub fn nth_weekday(year: i32, month: u32, weekday_mon0_wanted: u32, ordinal: i64) -> i64 {
    let first = days_from_civil(year, month, 1);
    let len = i64::from(month_len(year, month));
    let offset = if ordinal > 0 {
        i64::from((weekday_mon0_wanted + 7 - weekday_mon0(first)) % 7) + (ordinal - 1) * 7
    } else {
        len - 1 - i64::from((weekday_mon0(first + len - 1) + 7 - weekday_mon0_wanted) % 7)
            + (ordinal + 1) * 7
    };
    first + offset
}

pub fn minutes_of(iso: &str) -> Option<i64> {
    let part = |from: usize, to: usize| iso.get(from..to)?.parse::<u32>().ok();
    let (year, month, day) = (part(0, 4)?, part(5, 7)?, part(8, 10)?);
    let (hour, minute) = (part(11, 13)?, part(14, 16)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 {
        return None;
    }
    let days = days_from_civil(i32::try_from(year).ok()?, month, day);
    Some(days * 1_440 + i64::from(hour * 60 + minute))
}

pub fn iso_of(minutes: i64) -> String {
    let (year, month, day) = civil_from_days(minutes.div_euclid(1_440));
    let of_day = minutes.rem_euclid(1_440);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}", of_day / 60, of_day % 60)
}

pub fn weekday_of(date: &str) -> Option<u32> {
    Some(weekday_sun0(minutes_of(&format!("{}T00:00", date.get(..10)?))?.div_euclid(1_440)))
}
