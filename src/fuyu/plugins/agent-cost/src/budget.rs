use std::collections::BTreeSet;

use crate::totals::CostReport;

pub const BUDGET_MAX: f64 = 100_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BudgetPeriod {
    Day,
    Week,
}

impl BudgetPeriod {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Week => "week",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Budgets {
    pub day: f64,
    pub week: f64,
}

impl Budgets {
    pub fn sanitize(day: f64, week: f64) -> Self {
        let clean = |value: f64| {
            if value.is_finite() && value > 0.0 {
                value.min(BUDGET_MAX)
            } else {
                0.0
            }
        };
        Self {
            day: clean(day),
            week: clean(week),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BudgetAlert {
    pub key: String,
    pub period: BudgetPeriod,
    pub period_start: i64,
    pub spent: f64,
    pub budget: f64,
}

#[derive(Clone, Debug, Default)]
pub struct BudgetWatch {
    alerted: BTreeSet<String>,
    showing: Vec<String>,
}

impl BudgetWatch {
    pub fn alerted(&self) -> &BTreeSet<String> {
        &self.alerted
    }

    pub fn recall(&mut self, alerted: BTreeSet<String>) {
        self.alerted = alerted;
    }

    pub fn take(&mut self, report: &CostReport, budgets: Budgets) -> Vec<BudgetAlert> {
        let budgets = Budgets::sanitize(budgets.day, budgets.week);
        let mut alerts = Vec::new();
        for (period, budget, start, spent) in [
            (
                BudgetPeriod::Day,
                budgets.day,
                report.day_start,
                report.claude.today + report.codex.today,
            ),
            (
                BudgetPeriod::Week,
                budgets.week,
                report.week_start,
                report.claude.week + report.codex.week,
            ),
        ] {
            if budget <= 0.0 || !spent.is_finite() || spent < budget {
                continue;
            }
            let cents = (budget * 100.0).round() as i64;
            let key = format!("{}:{start}:{cents}", period.as_str());
            if !self.alerted.insert(key.clone()) {
                continue;
            }
            self.showing.push(key.clone());
            alerts.push(BudgetAlert {
                key,
                period,
                period_start: start,
                spent,
                budget,
            });
        }
        alerts
    }

    pub fn handed_back(&mut self) {
        for key in self.showing.drain(..) {
            self.alerted.remove(&key);
        }
    }

    pub fn acknowledged(&mut self) {
        self.showing.clear();
    }
}
