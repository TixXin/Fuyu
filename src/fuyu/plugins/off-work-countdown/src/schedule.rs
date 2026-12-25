use std::collections::BTreeMap;

use crate::model::{HolidayDay, OffWorkSettings, PaydayAdjust, RestMode, ShiftProblem, days_in_month, parse_clock_minutes, parse_date_key};

pub const DAY_MS: i64 = 86_400_000;
pub const MINUTE_MS: i64 = 60_000;
pub const BUBBLE_MS: i64 = 3 * MINUTE_MS;
pub const MAX_LOOKAHEAD_DAYS: i64 = 60;
pub const MAX_PAYDAY_SHIFT_DAYS: i64 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OffWorkPhase {
    ToLunch,
    ToOffWork,
    AfterWork,
    RestDay,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaydayInfo {
    pub date: String,
    pub days_left: u32,
    pub is_today: bool,
    pub adjusted: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EarningsInfo {
    pub earned: f64,
    pub daily_rate: f64,
    pub workdays_in_month: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OffWorkEvaluation {
    pub phase: OffWorkPhase,
    pub today_key: String,
    pub shift_key: String,
    pub today_workday: bool,
    pub overnight: bool,
    pub in_overnight_carry: bool,
    pub is_big_week: bool,
    pub in_lunch: bool,
    pub before_work: bool,
    pub holiday_name: Option<String>,
    pub makeup_workday_name: Option<String>,
    pub target_utc_ms: Option<i64>,
    pub remaining_ms: u64,
    pub off_work_remaining_ms: Option<u64>,
    pub lunch_end_utc_ms: Option<i64>,
    pub recent_clock_out_utc_ms: Option<i64>,
    pub recent_clock_out_key: Option<String>,
    pub rest_days_remaining: u32,
    pub work_progress: f64,
    pub payday: Option<PaydayInfo>,
    pub earnings: Option<EarningsInfo>,
}

pub fn format_date_key(year: i32, month: u8, day: u8) -> String {
    format!("{year:04}-{month:02}-{day:02}")
}

pub fn days_from_civil(year: i32, month: u8, day: u8) -> i64 {
    let y = i64::from(year) - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(month);
    let d = i64::from(day);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn civil_from_days(days: i64) -> (i32, u8, u8) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + i64::from(m <= 2);
    (year as i32, m as u8, d as u8)
}

pub fn weekday_of_day_num(day_num: i64) -> u8 {
    (day_num + 4).rem_euclid(7) as u8
}

pub fn weekday_of(year: i32, month: u8, day: u8) -> u8 {
    weekday_of_day_num(days_from_civil(year, month, day))
}

pub fn local_day_ms(day_num: i64, minutes: u32) -> i64 {
    day_num * DAY_MS + i64::from(minutes) * MINUTE_MS
}

pub fn to_utc_ms(local_ms: i64, utc_offset_min: i32) -> i64 {
    local_ms - i64::from(utc_offset_min) * MINUTE_MS
}

pub fn to_local_ms(utc_ms: i64, utc_offset_min: i32) -> i64 {
    utc_ms + i64::from(utc_offset_min) * MINUTE_MS
}

pub fn shift_month(year: i32, month: u8, delta: i32) -> (i32, u8) {
    let total = year * 12 + i32::from(month - 1) + delta;
    let next_year = total.div_euclid(12);
    let next_month = total.rem_euclid(12) as u8 + 1;
    (next_year, next_month)
}

pub fn holiday_query_range(utc_ms: i64, utc_offset_min: i32) -> (String, String) {
    let local_ms = to_local_ms(utc_ms, utc_offset_min);
    let (year, month, _) = civil_from_days(local_ms.div_euclid(DAY_MS));
    let (prev_y, prev_m) = shift_month(year, month, -1);
    let from = format_date_key(prev_y, prev_m, 1);
    let to = if month >= 11 {
        format_date_key(year + 1, 12, 31)
    } else {
        format_date_key(year + 1, 2, days_in_month(year + 1, 2))
    };
    (from, to)
}

pub fn is_big_week_date(year: i32, month: u8, day: u8, anchor_key: &str) -> bool {
    let (ay, am, ad) = parse_date_key(anchor_key).unwrap_or((2026, 1, 5));
    let anchor_num = days_from_civil(ay, am, ad);
    let anchor_mon = anchor_num - i64::from((weekday_of_day_num(anchor_num) + 6) % 7);
    let target_num = days_from_civil(year, month, day);
    let target_mon = target_num - i64::from((weekday_of_day_num(target_num) + 6) % 7);
    let week_diff = (target_mon - anchor_mon).div_euclid(7);
    week_diff.rem_euclid(2) == 0
}

pub fn is_workday_date(
    year: i32,
    month: u8,
    day: u8,
    settings: &OffWorkSettings,
    holidays: &BTreeMap<String, HolidayDay>,
) -> bool {
    let key = format_date_key(year, month, day);
    if settings.use_holidays
        && let Some(entry) = holidays.get(&key)
    {
        return !entry.off;
    }
    let dow = weekday_of(year, month, day);
    if dow == 0 {
        return false;
    }
    if dow == 6 {
        return match settings.rest_mode {
            RestMode::Double => false,
            RestMode::Single => true,
            RestMode::Alternate => !is_big_week_date(year, month, day, &settings.big_week_anchor),
        };
    }
    true
}

pub fn find_next_workday(
    start_day_num: i64,
    settings: &OffWorkSettings,
    holidays: &BTreeMap<String, HolidayDay>,
) -> Option<i64> {
    for offset in 0..MAX_LOOKAHEAD_DAYS {
        let candidate = start_day_num + offset;
        let (y, m, d) = civil_from_days(candidate);
        if is_workday_date(y, m, d, settings, holidays) {
            return Some(candidate);
        }
    }
    None
}

pub fn count_workdays_in_month(
    year: i32,
    month: u8,
    settings: &OffWorkSettings,
    holidays: &BTreeMap<String, HolidayDay>,
) -> u32 {
    let total = days_in_month(year, month);
    let mut count = 0;
    for day in 1..=total {
        if is_workday_date(year, month, day, settings, holidays) {
            count += 1;
        }
    }
    count
}

fn resolve_payday_for_month(
    year: i32,
    month: u8,
    settings: &OffWorkSettings,
    holidays: &BTreeMap<String, HolidayDay>,
) -> (i64, String, bool) {
    let clamped = settings.payday_day.clamp(1, days_in_month(year, month));
    let raw_num = days_from_civil(year, month, clamped);
    if settings.payday_adjust == PaydayAdjust::None {
        return (raw_num, format_date_key(year, month, clamped), false);
    }
    let step: i64 = match settings.payday_adjust {
        PaydayAdjust::Before => -1,
        PaydayAdjust::After => 1,
        PaydayAdjust::None => 0,
    };
    let mut cursor = raw_num;
    for _ in 0..MAX_PAYDAY_SHIFT_DAYS {
        let (y, m, d) = civil_from_days(cursor);
        if is_workday_date(y, m, d, settings, holidays) {
            return (cursor, format_date_key(y, m, d), cursor != raw_num);
        }
        cursor += step;
    }
    (raw_num, format_date_key(year, month, clamped), false)
}

pub fn compute_next_payday(
    utc_ms: i64,
    utc_offset_min: i32,
    settings: &OffWorkSettings,
    holidays: &BTreeMap<String, HolidayDay>,
) -> Option<PaydayInfo> {
    if !settings.payday_enabled {
        return None;
    }
    let local_ms = to_local_ms(utc_ms, utc_offset_min);
    let today_num = local_ms.div_euclid(DAY_MS);
    let (year, month, _) = civil_from_days(today_num);
    for delta in -1..=2 {
        let (y, m) = shift_month(year, month, delta);
        let (day_num, date, adjusted) = resolve_payday_for_month(y, m, settings, holidays);
        if day_num >= today_num {
            let days_left = (day_num - today_num) as u32;
            return Some(PaydayInfo { date, days_left, is_today: days_left == 0, adjusted });
        }
    }
    None
}

fn compute_work_progress(
    local_ms: i64,
    start_ms: i64,
    end_ms: i64,
    lunch: Option<(i64, i64)>,
) -> f64 {
    if local_ms <= start_ms {
        return 0.0;
    }
    if local_ms >= end_ms {
        return 1.0;
    }
    let lunch_ms = lunch.map_or(0, |(ls, le)| (le - ls).max(0));
    let total_work_ms = (end_ms - start_ms - lunch_ms).max(1);
    let mut worked_ms = local_ms - start_ms;
    if let Some((ls, le)) = lunch {
        if local_ms >= le {
            worked_ms -= lunch_ms;
        } else if local_ms > ls {
            worked_ms = ls - start_ms;
        }
    }
    (worked_ms as f64 / total_work_ms as f64).clamp(0.0, 1.0)
}

fn lunch_offsets(settings: &OffWorkSettings, start_min: u32, end_min: u32) -> Option<(u32, u32)> {
    if !settings.lunch_enabled {
        return None;
    }
    let lunch_start = parse_clock_minutes(&settings.lunch_start)?;
    let lunch_end = parse_clock_minutes(&settings.lunch_end)?;
    let shift_len = (i32::try_from(end_min).ok()? - i32::try_from(start_min).ok()?).rem_euclid(1440) as u32;
    let ls_off = (i32::try_from(lunch_start).ok()? - i32::try_from(start_min).ok()?).rem_euclid(1440) as u32;
    let le_off = (i32::try_from(lunch_end).ok()? - i32::try_from(start_min).ok()?).rem_euclid(1440) as u32;
    if ls_off > 0 && le_off < shift_len && le_off > ls_off {
        Some((ls_off, le_off))
    } else {
        None
    }
}

fn build_earnings(
    settings: &OffWorkSettings,
    holidays: &BTreeMap<String, HolidayDay>,
    year: i32,
    month: u8,
    worked: bool,
    progress: f64,
) -> Option<EarningsInfo> {
    if !settings.show_earnings {
        return None;
    }
    let workdays_in_month = count_workdays_in_month(year, month, settings, holidays);
    let daily_rate = if workdays_in_month > 0 { settings.monthly_salary / f64::from(workdays_in_month) } else { 0.0 };
    let earned = if worked { daily_rate * progress } else { 0.0 };
    Some(EarningsInfo { earned, daily_rate, workdays_in_month })
}

pub fn evaluate_off_work(
    utc_ms: i64,
    utc_offset_min: i32,
    settings: &OffWorkSettings,
    holidays: &BTreeMap<String, HolidayDay>,
) -> Result<OffWorkEvaluation, ShiftProblem> {
    let (start_min, end_min) = settings.validate_shift()?;
    let overnight = end_min < start_min;
    let local_ms = to_local_ms(utc_ms, utc_offset_min);
    let today_num = local_ms.div_euclid(DAY_MS);
    let (ty, tm, td) = civil_from_days(today_num);
    let today_key = format_date_key(ty, tm, td);
    let is_big_week = is_big_week_date(ty, tm, td, &settings.big_week_anchor);
    let today_workday = is_workday_date(ty, tm, td, settings, holidays);
    let holiday_entry = if settings.use_holidays { holidays.get(&today_key) } else { None };
    let holiday_name = holiday_entry.filter(|e| e.off).map(|e| e.name.clone());
    let makeup_workday_name = holiday_entry.filter(|e| !e.off).map(|e| e.name.clone());
    let lunch_off = lunch_offsets(settings, start_min, end_min);
    let payday = compute_next_payday(utc_ms, utc_offset_min, settings, holidays);

    let prev_num = today_num - 1;
    let (py, pm, pd) = civil_from_days(prev_num);
    let prev_key = format_date_key(py, pm, pd);
    let prev_workday = overnight && is_workday_date(py, pm, pd, settings, holidays);
    let prev_end_local = local_day_ms(today_num, end_min);

    if prev_workday && local_ms < prev_end_local {
        let start_local = local_day_ms(prev_num, start_min);
        let lunch_window = lunch_off.map(|(ls, le)| (start_local + i64::from(ls) * MINUTE_MS, start_local + i64::from(le) * MINUTE_MS));
        let work_progress = compute_work_progress(local_ms, start_local, prev_end_local, lunch_window);
        let off_work_rem = (prev_end_local - local_ms).max(0) as u64;
        let prev_entry = if settings.use_holidays { holidays.get(&prev_key) } else { None };
        let prev_makeup = prev_entry.filter(|e| !e.off).map(|e| e.name.clone());
        let earnings = build_earnings(settings, holidays, py, pm, true, work_progress);

        if let Some((ls, le)) = lunch_window {
            if settings.show_lunch_countdown && local_ms < ls {
                return Ok(OffWorkEvaluation {
                    phase: OffWorkPhase::ToLunch,
                    today_key,
                    shift_key: prev_key,
                    today_workday: true,
                    overnight: true,
                    in_overnight_carry: true,
                    is_big_week: is_big_week_date(py, pm, pd, &settings.big_week_anchor),
                    in_lunch: false,
                    before_work: false,
                    holiday_name: None,
                    makeup_workday_name: prev_makeup,
                    target_utc_ms: Some(to_utc_ms(ls, utc_offset_min)),
                    remaining_ms: (ls - local_ms).max(0) as u64,
                    off_work_remaining_ms: Some(off_work_rem),
                    lunch_end_utc_ms: Some(to_utc_ms(le, utc_offset_min)),
                    recent_clock_out_utc_ms: None,
                    recent_clock_out_key: None,
                    rest_days_remaining: 0,
                    work_progress,
                    payday,
                    earnings,
                });
            }
            let in_lunch = local_ms >= ls && local_ms < le;
            return Ok(OffWorkEvaluation {
                phase: OffWorkPhase::ToOffWork,
                today_key,
                shift_key: prev_key,
                today_workday: true,
                overnight: true,
                in_overnight_carry: true,
                is_big_week: is_big_week_date(py, pm, pd, &settings.big_week_anchor),
                in_lunch,
                before_work: false,
                holiday_name: None,
                makeup_workday_name: prev_makeup,
                target_utc_ms: Some(to_utc_ms(prev_end_local, utc_offset_min)),
                remaining_ms: off_work_rem,
                off_work_remaining_ms: Some(off_work_rem),
                lunch_end_utc_ms: if in_lunch { Some(to_utc_ms(le, utc_offset_min)) } else { None },
                recent_clock_out_utc_ms: None,
                recent_clock_out_key: None,
                rest_days_remaining: 0,
                work_progress,
                payday,
                earnings,
            });
        }

        return Ok(OffWorkEvaluation {
            phase: OffWorkPhase::ToOffWork,
            today_key,
            shift_key: prev_key,
            today_workday: true,
            overnight: true,
            in_overnight_carry: true,
            is_big_week: is_big_week_date(py, pm, pd, &settings.big_week_anchor),
            in_lunch: false,
            before_work: false,
            holiday_name: None,
            makeup_workday_name: prev_makeup,
            target_utc_ms: Some(to_utc_ms(prev_end_local, utc_offset_min)),
            remaining_ms: off_work_rem,
            off_work_remaining_ms: Some(off_work_rem),
            lunch_end_utc_ms: None,
            recent_clock_out_utc_ms: None,
            recent_clock_out_key: None,
            rest_days_remaining: 0,
            work_progress,
            payday,
            earnings,
        });
    }

    let overnight_clock_out = if prev_workday && local_ms >= prev_end_local {
        Some((to_utc_ms(prev_end_local, utc_offset_min), prev_key.clone()))
    } else {
        None
    };

    if !today_workday {
        let next_work = find_next_workday(today_num + 1, settings, holidays);
        let (target_utc_ms, remaining_ms, rest_days_remaining) = match next_work {
            Some(next_num) => {
                let target_local = local_day_ms(next_num, start_min);
                (Some(to_utc_ms(target_local, utc_offset_min)), (target_local - local_ms).max(0) as u64, (next_num - today_num).max(1) as u32)
            }
            None => (None, 0, MAX_LOOKAHEAD_DAYS as u32),
        };
        let (recent_clock_out_utc_ms, recent_clock_out_key) = overnight_clock_out.unzip();
        return Ok(OffWorkEvaluation {
            phase: OffWorkPhase::RestDay,
            today_key: today_key.clone(),
            shift_key: today_key,
            today_workday: false,
            overnight,
            in_overnight_carry: false,
            is_big_week,
            in_lunch: false,
            before_work: false,
            holiday_name,
            makeup_workday_name: None,
            target_utc_ms,
            remaining_ms,
            off_work_remaining_ms: None,
            lunch_end_utc_ms: None,
            recent_clock_out_utc_ms,
            recent_clock_out_key,
            rest_days_remaining,
            work_progress: 1.0,
            payday,
            earnings: build_earnings(settings, holidays, ty, tm, false, 0.0),
        });
    }

    let start_local = local_day_ms(today_num, start_min);
    let end_local = if overnight { local_day_ms(today_num + 1, end_min) } else { local_day_ms(today_num, end_min) };
    let lunch_window = lunch_off.map(|(ls, le)| (start_local + i64::from(ls) * MINUTE_MS, start_local + i64::from(le) * MINUTE_MS));

    if local_ms < start_local {
        let (recent_clock_out_utc_ms, recent_clock_out_key) = overnight_clock_out.unzip();
        return Ok(OffWorkEvaluation {
            phase: OffWorkPhase::AfterWork,
            today_key: today_key.clone(),
            shift_key: today_key,
            today_workday: true,
            overnight,
            in_overnight_carry: false,
            is_big_week,
            in_lunch: false,
            before_work: true,
            holiday_name: None,
            makeup_workday_name,
            target_utc_ms: Some(to_utc_ms(start_local, utc_offset_min)),
            remaining_ms: (start_local - local_ms).max(0) as u64,
            off_work_remaining_ms: Some((end_local - local_ms).max(0) as u64),
            lunch_end_utc_ms: None,
            recent_clock_out_utc_ms,
            recent_clock_out_key,
            rest_days_remaining: 0,
            work_progress: 0.0,
            payday,
            earnings: build_earnings(settings, holidays, ty, tm, true, 0.0),
        });
    }

    if local_ms >= end_local {
        let next_work = find_next_workday(today_num + 1, settings, holidays);
        let (target_utc_ms, remaining_ms, rest_days_remaining) = match next_work {
            Some(next_num) => {
                let target_local = local_day_ms(next_num, start_min);
                (Some(to_utc_ms(target_local, utc_offset_min)), (target_local - local_ms).max(0) as u64, (next_num - today_num - 1).max(0) as u32)
            }
            None => (None, 0, MAX_LOOKAHEAD_DAYS as u32),
        };
        return Ok(OffWorkEvaluation {
            phase: OffWorkPhase::AfterWork,
            today_key: today_key.clone(),
            shift_key: today_key.clone(),
            today_workday: true,
            overnight,
            in_overnight_carry: false,
            is_big_week,
            in_lunch: false,
            before_work: false,
            holiday_name: None,
            makeup_workday_name,
            target_utc_ms,
            remaining_ms,
            off_work_remaining_ms: None,
            lunch_end_utc_ms: None,
            recent_clock_out_utc_ms: Some(to_utc_ms(end_local, utc_offset_min)),
            recent_clock_out_key: Some(today_key),
            rest_days_remaining,
            work_progress: 1.0,
            payday,
            earnings: build_earnings(settings, holidays, ty, tm, true, 1.0),
        });
    }

    let work_progress = compute_work_progress(local_ms, start_local, end_local, lunch_window);
    let off_work_rem = (end_local - local_ms).max(0) as u64;
    let earnings = build_earnings(settings, holidays, ty, tm, true, work_progress);

    if let Some((ls, le)) = lunch_window {
        if settings.show_lunch_countdown && local_ms < ls {
            return Ok(OffWorkEvaluation {
                phase: OffWorkPhase::ToLunch,
                today_key: today_key.clone(),
                shift_key: today_key,
                today_workday: true,
                overnight,
                in_overnight_carry: false,
                is_big_week,
                in_lunch: false,
                before_work: false,
                holiday_name: None,
                makeup_workday_name,
                target_utc_ms: Some(to_utc_ms(ls, utc_offset_min)),
                remaining_ms: (ls - local_ms).max(0) as u64,
                off_work_remaining_ms: Some(off_work_rem),
                lunch_end_utc_ms: Some(to_utc_ms(le, utc_offset_min)),
                recent_clock_out_utc_ms: None,
                recent_clock_out_key: None,
                rest_days_remaining: 0,
                work_progress,
                payday,
                earnings,
            });
        }
        let in_lunch = local_ms >= ls && local_ms < le;
        return Ok(OffWorkEvaluation {
            phase: OffWorkPhase::ToOffWork,
            today_key: today_key.clone(),
            shift_key: today_key,
            today_workday: true,
            overnight,
            in_overnight_carry: false,
            is_big_week,
            in_lunch,
            before_work: false,
            holiday_name: None,
            makeup_workday_name,
            target_utc_ms: Some(to_utc_ms(end_local, utc_offset_min)),
            remaining_ms: off_work_rem,
            off_work_remaining_ms: Some(off_work_rem),
            lunch_end_utc_ms: if in_lunch { Some(to_utc_ms(le, utc_offset_min)) } else { None },
            recent_clock_out_utc_ms: None,
            recent_clock_out_key: None,
            rest_days_remaining: 0,
            work_progress,
            payday,
            earnings,
        });
    }

    Ok(OffWorkEvaluation {
        phase: OffWorkPhase::ToOffWork,
        today_key: today_key.clone(),
        shift_key: today_key,
        today_workday: true,
        overnight,
        in_overnight_carry: false,
        is_big_week,
        in_lunch: false,
        before_work: false,
        holiday_name: None,
        makeup_workday_name,
        target_utc_ms: Some(to_utc_ms(end_local, utc_offset_min)),
        remaining_ms: off_work_rem,
        off_work_remaining_ms: Some(off_work_rem),
        lunch_end_utc_ms: None,
        recent_clock_out_utc_ms: None,
        recent_clock_out_key: None,
        rest_days_remaining: 0,
        work_progress,
        payday,
        earnings,
    })
}

pub fn bubble_window(eval: &OffWorkEvaluation, settings: &OffWorkSettings, utc_ms: i64) -> Option<(String, u64)> {
    if !settings.off_work_bubble {
        return None;
    }
    let clock_out = eval.recent_clock_out_utc_ms?;
    let key = eval.recent_clock_out_key.clone()?;
    if utc_ms >= clock_out && utc_ms < clock_out + BUBBLE_MS {
        let left = (clock_out + BUBBLE_MS - utc_ms) as u64;
        return Some((key, left));
    }
    None
}

pub fn next_clock_out_utc_ms(
    utc_ms: i64,
    utc_offset_min: i32,
    settings: &OffWorkSettings,
    holidays: &BTreeMap<String, HolidayDay>,
) -> Option<i64> {
    let (start_min, end_min) = settings.validate_shift().ok()?;
    let overnight = end_min < start_min;
    let local_ms = to_local_ms(utc_ms, utc_offset_min);
    let today_num = local_ms.div_euclid(DAY_MS);
    if overnight {
        let (py, pm, pd) = civil_from_days(today_num - 1);
        if is_workday_date(py, pm, pd, settings, holidays) {
            let prev_end = local_day_ms(today_num, end_min);
            if prev_end > local_ms {
                return Some(to_utc_ms(prev_end, utc_offset_min));
            }
        }
    }
    for offset in 0..MAX_LOOKAHEAD_DAYS {
        let candidate = today_num + offset;
        let (y, m, d) = civil_from_days(candidate);
        if !is_workday_date(y, m, d, settings, holidays) {
            continue;
        }
        let end_local = if overnight { local_day_ms(candidate + 1, end_min) } else { local_day_ms(candidate, end_min) };
        if end_local > local_ms {
            return Some(to_utc_ms(end_local, utc_offset_min));
        }
    }
    None
}

pub fn next_transition_utc_ms(eval: &OffWorkEvaluation, utc_ms: i64, utc_offset_min: i32) -> i64 {
    let local_ms = to_local_ms(utc_ms, utc_offset_min);
    let next_midnight_local = (local_ms.div_euclid(DAY_MS) + 1) * DAY_MS;
    let mut best = to_utc_ms(next_midnight_local, utc_offset_min);
    for candidate in [eval.target_utc_ms, eval.lunch_end_utc_ms].into_iter().flatten() {
        if candidate > utc_ms && candidate < best {
            best = candidate;
        }
    }
    if let Some(clock_out) = eval.recent_clock_out_utc_ms {
        let bubble_end = clock_out + BUBBLE_MS;
        if bubble_end > utc_ms && bubble_end < best {
            best = bubble_end;
        }
    }
    best
}

pub fn duration_parts(ms: u64) -> (u64, u64, u64, u64) {
    let total_sec = ms / 1_000;
    let days = total_sec / 86_400;
    let hours = (total_sec % 86_400) / 3_600;
    let minutes = (total_sec % 3_600) / 60;
    let seconds = total_sec % 60;
    (days, hours, minutes, seconds)
}

pub fn format_hero_clock(ms: u64, show_seconds: bool, zh: bool) -> String {
    let (days, hours, minutes, seconds) = duration_parts(ms);
    let clock = if show_seconds {
        format!("{hours:02}:{minutes:02}:{seconds:02}")
    } else {
        format!("{hours:02}:{minutes:02}")
    };
    if days > 0 {
        if zh { format!("{days}天 {clock}") } else { format!("{days}d {clock}") }
    } else {
        clock
    }
}

pub fn format_bar_clock(ms: u64, show_seconds: bool, zh: bool) -> String {
    let (days, hours, minutes, seconds) = duration_parts(ms);
    if days > 0 {
        return match (zh, hours > 0) {
            (true, true) => format!("{days}天{hours}时"),
            (true, false) => format!("{days}天"),
            (false, true) => format!("{days}d {hours}h"),
            (false, false) => format!("{days}d"),
        };
    }
    if show_seconds {
        format!("{hours:02}:{minutes:02}:{seconds:02}")
    } else {
        format!("{hours:02}:{minutes:02}")
    }
}

pub fn format_money(amount: f64, symbol: &str) -> String {
    format!("{symbol}{amount:.2}")
}
