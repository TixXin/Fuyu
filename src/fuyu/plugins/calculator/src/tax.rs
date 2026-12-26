#[derive(Clone, Copy, Debug)]
pub struct Bracket {
    pub up_to: f64,
    pub rate: f64,
    pub quick: f64,
}

pub const ANNUAL_BRACKETS: [Bracket; 7] = [
    Bracket { up_to: 36_000.0, rate: 0.03, quick: 0.0 },
    Bracket { up_to: 144_000.0, rate: 0.10, quick: 2_520.0 },
    Bracket { up_to: 300_000.0, rate: 0.20, quick: 16_920.0 },
    Bracket { up_to: 420_000.0, rate: 0.25, quick: 31_920.0 },
    Bracket { up_to: 660_000.0, rate: 0.30, quick: 52_920.0 },
    Bracket { up_to: 960_000.0, rate: 0.35, quick: 85_920.0 },
    Bracket { up_to: f64::INFINITY, rate: 0.45, quick: 181_920.0 },
];

pub const MONTHLY_BRACKETS: [Bracket; 7] = [
    Bracket { up_to: 3_000.0, rate: 0.03, quick: 0.0 },
    Bracket { up_to: 12_000.0, rate: 0.10, quick: 210.0 },
    Bracket { up_to: 25_000.0, rate: 0.20, quick: 1_410.0 },
    Bracket { up_to: 35_000.0, rate: 0.25, quick: 2_660.0 },
    Bracket { up_to: 55_000.0, rate: 0.30, quick: 4_410.0 },
    Bracket { up_to: 80_000.0, rate: 0.35, quick: 7_160.0 },
    Bracket { up_to: f64::INFINITY, rate: 0.45, quick: 15_160.0 },
];

pub const BASIC_DEDUCTION: f64 = 5_000.0;
pub const DEFAULT_INSURANCE_PERCENT: f64 = 22.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BonusMode {
    Separate,
    Merged,
}

#[derive(Clone, Copy, Debug)]
pub struct SalaryInput {
    pub salary: f64,
    pub insurance: f64,
    pub special: f64,
    pub bonus: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MonthRow {
    pub month: u32,
    pub tax: f64,
    pub net: f64,
    pub rate: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SalaryResult {
    pub months: Vec<MonthRow>,
    pub salary_tax: f64,
    pub bonus_separate_tax: f64,
    pub bonus_merged_tax: f64,
    pub bonus_best: BonusMode,
    pub total_tax: f64,
    pub annual_net: f64,
    pub average_net: f64,
}

fn round2(value: f64) -> f64 {
    let r = (value * 100.0).round() / 100.0;
    if r == 0.0 { 0.0 } else { r }
}

pub fn normalize_insurance_percent(raw: f64) -> f64 {
    if !raw.is_finite() {
        return DEFAULT_INSURANCE_PERCENT;
    }
    ((raw * 10.0).round() / 10.0).clamp(0.0, 50.0)
}

pub fn bracket_of(taxable: f64, table: &[Bracket]) -> Bracket {
    table
        .iter()
        .copied()
        .find(|bracket| taxable <= bracket.up_to)
        .unwrap_or(table[table.len() - 1])
}

pub fn tax_on(taxable: f64, table: &[Bracket]) -> f64 {
    if taxable <= 0.0 {
        return 0.0;
    }
    let bracket = bracket_of(taxable, table);
    round2(taxable * bracket.rate - bracket.quick)
}

pub fn bonus_tax(bonus: f64) -> f64 {
    if bonus <= 0.0 {
        return 0.0;
    }
    let bracket = bracket_of(bonus / 12.0, &MONTHLY_BRACKETS);
    round2(bonus * bracket.rate - bracket.quick)
}

pub fn estimate_insurance(salary: f64, rate_percent: f64) -> f64 {
    round2(salary.max(0.0) * rate_percent / 100.0)
}

pub fn monthly_taxable(input: SalaryInput) -> f64 {
    input.salary - input.insurance - BASIC_DEDUCTION - input.special
}

pub fn salary_tax(input: SalaryInput) -> SalaryResult {
    let per_month = monthly_taxable(input);
    let mut months = Vec::with_capacity(12);
    let mut paid = 0.0;
    for month in 1..=12 {
        let cumulative = (per_month * f64::from(month)).max(0.0);
        let due = tax_on(cumulative, &ANNUAL_BRACKETS);
        let tax = round2((due - paid).max(0.0));
        paid = round2(paid + tax);
        let rate = if cumulative > 0.0 {
            bracket_of(cumulative, &ANNUAL_BRACKETS).rate
        } else {
            0.0
        };
        months.push(MonthRow {
            month,
            tax,
            net: round2(input.salary - input.insurance - tax),
            rate,
        });
    }
    let bonus = input.bonus.max(0.0);
    let bonus_separate_tax = bonus_tax(bonus);
    let merged_total = tax_on((per_month * 12.0 + bonus).max(0.0), &ANNUAL_BRACKETS);
    let bonus_merged_tax = round2((merged_total - paid).max(0.0));
    let bonus_best = if bonus_separate_tax <= bonus_merged_tax {
        BonusMode::Separate
    } else {
        BonusMode::Merged
    };
    let best_bonus_tax = bonus_separate_tax.min(bonus_merged_tax);
    let total_tax = round2(paid + best_bonus_tax);
    let annual_net = round2((input.salary - input.insurance) * 12.0 + bonus - total_tax);
    SalaryResult {
        months,
        salary_tax: paid,
        bonus_separate_tax,
        bonus_merged_tax,
        bonus_best,
        total_tax,
        annual_net,
        average_net: round2(annual_net / 12.0),
    }
}
