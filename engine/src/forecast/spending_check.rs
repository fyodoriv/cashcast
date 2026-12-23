//! What the forecast assumes for spending, pay and extra income, set against your last 12
//! months, and what it would give if spending matched them.
//!
//! The facts feed the net worth assumption rows. The maths of net worth stays in
//! `net_worth`; this file only reads one forecast run and the history.

use super::model::{History, Inputs, Row, median12, run};
use crate::moneywiz_outliers::month_outlier_strict;
use chrono::NaiveDate;
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;

/// The setting and the last 12 months are "close" within this share of the setting.
const CLOSE_PERCENT: i64 = 10;

/// What sets the monthly spending in the forecast.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decider {
    /// The spending method gives more than the baseline in every month.
    Method,
    /// The baseline fills the month up (always, with the flat baseline method).
    Setting,
    /// The baseline fills up some months only.
    Mixed,
}

#[derive(Clone, Debug)]
pub struct SpendingFacts {
    /// What the forecast spends a month (the average of its first 12 whole months).
    pub used: Decimal,
    /// Where `used` comes from: "your setting" when the baseline decides, the method's name
    /// when the method decides.
    pub source: String,
    pub decider: Decider,
    /// The average month of the last 12 months, without the skipped categories: the
    /// forecast spends nothing on them, so both numbers count the same things.
    pub last12: Decimal,
    /// What the skipped categories (`[forecast] skip`) averaged a month.
    pub skipped: Decimal,
    /// The same average without the unusual costs.
    pub typical: Decimal,
    /// The unusual costs left out of `typical`: category label and month.
    pub left_out: Vec<(String, NaiveDate)>,
    /// In how many of the 12 months an unusual cost came up.
    pub unusual_months: usize,
    /// What unusual costs averaged a month over the year.
    pub unusual_per_month: Decimal,
    pub pay_per_cheque: Decimal,
    pub cheques_year: Decimal,
    pub extra_income_year: Decimal,
    /// The forecast rows when spending equals the 12-month average. Set only when the
    /// setting is more than 10 % away from that average.
    pub as_last_year: Option<Vec<Row>>,
}

/// True when the 12-month average is more than 10 % away from what the forecast uses.
pub fn differs(used: Decimal, last12: Decimal) -> bool {
    (last12 - used).abs() * Decimal::from(100) > used.abs() * Decimal::from(CLOSE_PERCENT)
}

fn cents(d: Decimal) -> i64 {
    (d * Decimal::from(100)).round().to_i64().unwrap_or(0)
}

/// Category months of the last 12 that are unusual costs: a month at least 8 times the
/// category's median month (16 times for travel and tax), and at least $500.
fn one_time(inputs: &Inputs, hist: &History) -> Vec<(String, NaiveDate, Decimal)> {
    let idx = hist.last12(inputs.start);
    let mut out = Vec::new();
    for (cat, s) in &hist.spending {
        if Some(cat) == inputs.rent_category.as_ref() {
            continue;
        }
        let median = cents(median12(s, &idx));
        for &i in &idx {
            let month = cents(s[i]);
            if month_outlier_strict(cat, month, median, month) {
                out.push((cat.clone(), hist.months[i], s[i]));
            }
        }
    }
    out.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
    out
}

/// The facts from one forecast run. `whole` is that run with every month whole (the first
/// month too), `inputs` and `hist` are what it ran on. None when there are no months.
pub fn check(inputs: &Inputs, hist: &History, whole: &[Row]) -> Option<SpendingFacts> {
    let rows = &whole[..whole.len().min(12)];
    if rows.is_empty() {
        return None;
    }
    let n = Decimal::from(rows.len() as i64);
    let year = Decimal::from(12);
    let sum = |f: &dyn Fn(&Row) -> Decimal| rows.iter().map(f).sum::<Decimal>();
    let used = (sum(&|r| r.expenses) / n).round_dp(2);
    let cheques = sum(&|r| Decimal::from(r.paycheques));
    let salary = sum(&|r| r.net_salary);
    let all12 = hist.monthly_spending(inputs.start).round_dp(2);
    let hist = &hist.without(&inputs.skip_categories);
    let last12 = hist.monthly_spending(inputs.start).round_dp(2);
    let left = one_time(inputs, hist);
    let left_total: Decimal = left.iter().map(|(_, _, v)| *v).sum();
    let typical = (last12 - left_total / year).round_dp(2);
    // The baseline fills a month up when the method gives less (model::run, untracked).
    let filled = rows.iter().filter(|r| r.untracked > Decimal::ZERO).count();
    let (decider, source) = if inputs.method == "flat baseline" || filled * 2 > rows.len() {
        (Decider::Setting, "your setting".to_string())
    } else if filled == 0 {
        (Decider::Method, inputs.method.clone())
    } else {
        (
            Decider::Mixed,
            format!(
                "{}, filled up to your setting in {filled} of {} months",
                inputs.method,
                rows.len()
            ),
        )
    };
    let mut months: Vec<NaiveDate> = left.iter().map(|(_, m, _)| *m).collect();
    months.dedup();
    // The same run with the baseline set to the 12-month average.
    let as_last_year = if differs(used, last12) && last12 > Decimal::ZERO {
        let mut alt = inputs.clone();
        alt.method = "flat baseline".into();
        alt.baseline = last12;
        run(&alt, hist).ok()
    } else {
        None
    };
    Some(SpendingFacts {
        used,
        source,
        decider,
        last12,
        skipped: all12 - last12,
        typical,
        left_out: left.into_iter().map(|(c, m, _)| (c, m)).collect(),
        unusual_months: months.len(),
        unusual_per_month: (left_total / year).round_dp(2),
        pay_per_cheque: if cheques.is_zero() {
            Decimal::ZERO
        } else {
            (salary / cheques).round_dp(2)
        },
        cheques_year: (cheques * year / n).round_dp(1),
        extra_income_year: (sum(&|r| r.extra_income) * year / n).round_dp(2),
        as_last_year,
    })
}
