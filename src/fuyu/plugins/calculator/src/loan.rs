pub const DEFAULT_COMMERCIAL_RATE: f64 = 3.1;
pub const DEFAULT_FUND_RATE: f64 = 2.6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepayMethod {
    Annuity,
    Principal,
}

#[derive(Clone, Copy, Debug)]
pub struct LoanPart {
    pub amount: f64,
    pub rate: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LoanResult {
    pub first_payment: f64,
    pub last_payment: f64,
    pub monthly_drop: f64,
    pub total_interest: f64,
    pub total_payment: f64,
}

pub fn annuity(amount: f64, annual_rate: f64, months: i32) -> LoanResult {
    if amount <= 0.0 || months <= 0 {
        return LoanResult::default();
    }
    let n = f64::from(months);
    let r = annual_rate / 100.0 / 12.0;
    let payment = if r == 0.0 {
        amount / n
    } else {
        let factor = (1.0 + r).powi(months);
        (amount * r * factor) / (factor - 1.0)
    };
    let total_payment = payment * n;
    LoanResult {
        first_payment: payment,
        last_payment: payment,
        monthly_drop: 0.0,
        total_interest: total_payment - amount,
        total_payment,
    }
}

pub fn equal_principal(amount: f64, annual_rate: f64, months: i32) -> LoanResult {
    if amount <= 0.0 || months <= 0 {
        return LoanResult::default();
    }
    let n = f64::from(months);
    let r = annual_rate / 100.0 / 12.0;
    let principal = amount / n;
    let total_interest = (amount * r * (n + 1.0)) / 2.0;
    LoanResult {
        first_payment: principal + amount * r,
        last_payment: principal + principal * r,
        monthly_drop: principal * r,
        total_interest,
        total_payment: amount + total_interest,
    }
}

fn add(a: LoanResult, b: LoanResult) -> LoanResult {
    LoanResult {
        first_payment: a.first_payment + b.first_payment,
        last_payment: a.last_payment + b.last_payment,
        monthly_drop: a.monthly_drop + b.monthly_drop,
        total_interest: a.total_interest + b.total_interest,
        total_payment: a.total_payment + b.total_payment,
    }
}

pub fn combined_loan(parts: &[LoanPart], years: f64, method: RepayMethod) -> LoanResult {
    if !years.is_finite() || years <= 0.0 || years > 50.0 {
        return LoanResult::default();
    }
    let months = (years * 12.0).round() as i32;
    let compute = match method {
        RepayMethod::Annuity => annuity,
        RepayMethod::Principal => equal_principal,
    };
    parts
        .iter()
        .filter(|part| part.amount > 0.0)
        .fold(LoanResult::default(), |acc, part| {
            add(acc, compute(part.amount, part.rate, months))
        })
}
