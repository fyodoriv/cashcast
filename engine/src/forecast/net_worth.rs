//! Net worth by month: pure functions, no file access.
//!
//! Design: docs/plans/2026-12-22-net-worth-forecast.md.
//! - `net_worth = cash + investments + crypto - debts`, exact to the cent.
//! - Investing moves money from cash to investments: it adds 0 to net worth.
//! - The 80 % range is a seeded Monte Carlo (fixed seed, no clock).

use crate::core::pyjson::Json;
use chrono::NaiveDate;
use rust_decimal::Decimal;
use rust_decimal::prelude::{FromPrimitive, ToPrimitive};
use std::collections::BTreeMap;

/// Backtest origins needed before a range is shown.
pub const MIN_ORIGINS: usize = 6;
pub const PATHS: usize = 10_000;
const SEED: u64 = 0x5EED_CA5C_A57D_2026;

/// Where the money stands today, by part. `debts` is a positive amount owed.
#[derive(Debug, Clone, PartialEq)]
pub struct Start {
    pub cash: Decimal,
    pub investments: Decimal,
    pub crypto: Decimal,
    pub debts: Decimal,
    /// Items that are none of the four (a home, say). Not projected.
    pub other: Decimal,
}

fn dec(x: f64) -> Decimal {
    Decimal::from_f64(x).unwrap_or_default().round_dp(2)
}

impl Start {
    /// From the net total's `by_kind` (a debt is negative there).
    pub fn from_kinds(kinds: &BTreeMap<String, f64>) -> Start {
        let k = |n: &str| dec(kinds.get(n).copied().unwrap_or(0.0));
        let known = ["cash", "investment", "crypto", "debt"];
        let other = kinds
            .iter()
            .filter(|(n, _)| !known.contains(&n.as_str()))
            .fold(Decimal::ZERO, |a, (_, v)| a + dec(*v));
        Start {
            cash: k("cash"),
            investments: k("investment"),
            crypto: k("crypto"),
            debts: -k("debt"),
            other,
        }
    }

    pub fn net_worth(&self) -> Decimal {
        self.cash + self.investments + self.crypto - self.debts
    }
}

/// One forecast month: cash at month end (after investing) and what goes in.
#[derive(Debug, Clone)]
pub struct CashMonth {
    pub month: NaiveDate,
    pub cash_end: Decimal,
    pub to_invest: Decimal,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Assumption {
    pub id: String,
    pub label: String,
    pub value: f64,
    pub low: f64,
    pub high: f64,
    pub unit: &'static str,
    pub source: String,
    pub as_of: String,
    pub confidence: String,
    pub change_where: String,
}

#[derive(Debug, Clone)]
pub struct Assumptions {
    /// Stocks, a year, after the fund fee.
    pub equity: f64,
    pub bonds: f64,
    pub crypto: f64,
    pub vol_equity: f64,
    pub vol_crypto: f64,
    pub corr: f64,
    pub inflation: f64,
    /// Share of investments in stocks (the rest is bonds).
    pub equity_share: f64,
    /// Payroll contributions a month (group RRSP, match, share plan).
    pub payroll: Decimal,
    pub rows: Vec<Assumption>,
}

fn find<'a>(evidence: &'a Json, id: &str) -> Option<&'a Json> {
    match evidence.get("facts") {
        Some(Json::List(l)) => l
            .iter()
            .rev()
            .find(|f| f.get("id").is_some_and(|i| i.py_str() == id)),
        _ => None,
    }
}

fn num(j: &Json) -> Option<f64> {
    match j {
        Json::Int(i) => Some(*i as f64),
        Json::Float(f) => Some(*f),
        _ => None,
    }
}

struct Fact {
    value: f64,
    source: String,
    as_of: String,
    confidence: String,
}

fn fact(evidence: &Json, id: &str, default: f64) -> Fact {
    let f = find(evidence, id);
    let text = |k: &str| f.and_then(|f| f.get(k)).map(Json::py_str).unwrap_or_default();
    match f.and_then(|f| f.get("value")).and_then(num) {
        Some(value) => Fact {
            value,
            source: text("source"),
            as_of: text("as_of"),
            confidence: text("confidence"),
        },
        None => Fact {
            value: default,
            source: String::new(),
            as_of: String::new(),
            confidence: "heuristic".into(),
        },
    }
}

/// Share of investments in stocks for the owner's risk word.
pub fn equity_share(risk: &str) -> f64 {
    match risk {
        "conservative" => 0.4,
        "balanced" => 0.6,
        "all-equity" => 1.0,
        _ => 0.8,
    }
}

/// The assumptions, from `invest_evidence` (already merged with the user's own
/// facts by `id`). `payroll` is the configured monthly contribution, if any.
pub fn assumptions(evidence: &Json, risk: &str, payroll: Option<Decimal>) -> Assumptions {
    let eq = fact(evidence, "pag-equity", 0.065);
    let fee = fact(evidence, "etf-mers", 0.0019);
    let bond = fact(evidence, "pag-fixed-income", 0.032);
    let cash = fact(evidence, "pag-short-term", 0.024);
    let infl = fact(evidence, "pag-inflation", 0.021);
    let band = fact(evidence, "return-band", 0.02).value;
    let ve = fact(evidence, "vol-equity", 0.15);
    let vc = fact(evidence, "vol-crypto", 0.75);
    let co = fact(evidence, "corr-equity-crypto", 0.2);
    let share = equity_share(risk);
    let equity = eq.value - fee.value;
    let ev = |id: &str| format!("knowledge/invest_evidence.toml in your own folder, id {id}");
    let row = |id: &str, label: &str, v: f64, lo: f64, hi: f64, unit, f: &Fact, w: String| Assumption {
        id: id.into(),
        label: label.into(),
        value: v,
        low: lo,
        high: hi,
        unit,
        source: f.source.clone(),
        as_of: f.as_of.clone(),
        confidence: f.confidence.clone(),
        change_where: w,
    };
    let none = Fact {
        value: 0.0,
        source: String::new(),
        as_of: String::new(),
        confidence: "heuristic".into(),
    };
    let payroll_amt = payroll.unwrap_or(Decimal::ZERO);
    let rows = vec![
        row("pag-equity", "Stocks grow (after the fund fee)", equity, equity - band, equity + band, "per_year", &eq, ev("pag-equity")),
        row("pag-fixed-income", "Bonds grow", bond.value, bond.value - band, bond.value + band, "per_year", &bond, ev("pag-fixed-income")),
        row(
            "equity-share",
            "Share of investments in stocks",
            share,
            share,
            share,
            "ratio",
            &none,
            "goals.risk in your profile.toml".into(),
        ),
        row(
            "crypto-growth",
            "Crypto grows (no evidence for a number, so 0 %)",
            0.0,
            -0.5,
            0.5,
            "per_year",
            &none,
            "not changeable yet".into(),
        ),
        row(
            "cash-interest",
            "Cash earns (not counted, so the figure is not too rosy)",
            0.0,
            0.0,
            cash.value,
            "per_year",
            &cash,
            ev("pag-short-term"),
        ),
        row("vol-equity", "Stocks swing a year (sets the range)", ve.value, ve.value, ve.value, "per_year", &ve, ev("vol-equity")),
        row("vol-crypto", "Crypto swings a year (sets the range)", vc.value, vc.value, vc.value, "per_year", &vc, ev("vol-crypto")),
        row("corr-equity-crypto", "Stocks and crypto move together", co.value, co.value, co.value, "ratio", &co, ev("corr-equity-crypto")),
        row("pag-inflation", "Prices rise (for today's dollars)", infl.value, infl.value - band, infl.value + band, "per_year", &infl, ev("pag-inflation")),
        Assumption {
            id: "payroll-contributions".into(),
            label: if payroll_amt.is_zero() {
                "Payroll contributions a month (not counted, so the forecast may be low)".into()
            } else {
                "Payroll contributions a month".into()
            },
            value: payroll_amt.to_f64().unwrap_or(0.0),
            low: payroll_amt.to_f64().unwrap_or(0.0),
            high: payroll_amt.to_f64().unwrap_or(0.0),
            unit: "per_month",
            source: String::new(),
            as_of: String::new(),
            confidence: if payroll.is_some() { "estimate" } else { "heuristic" }.into(),
            change_where: "payroll_contribution_month in your cashcast.toml".into(),
        },
    ];
    Assumptions {
        equity,
        bonds: bond.value,
        crypto: 0.0,
        vol_equity: ve.value,
        vol_crypto: vc.value,
        corr: co.value.clamp(-0.99, 0.99),
        inflation: infl.value,
        equity_share: share,
        payroll: payroll_amt,
        rows,
    }
}

/// Monthly rate for a yearly one: `(1 + y)^(1/12) - 1`.
pub fn monthly(yearly: f64) -> f64 {
    (1.0 + yearly).powf(1.0 / 12.0) - 1.0
}

/// Growth of the investment pot a month (stocks and bonds, rebalanced).
fn pot_rate(a: &Assumptions) -> f64 {
    a.equity_share * monthly(a.equity) + (1.0 - a.equity_share) * monthly(a.bonds)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Month {
    pub month: NaiveDate,
    pub cash: Decimal,
    pub to_invest: Decimal,
    pub to_invest_note: Option<String>,
    pub payroll: Decimal,
    pub growth: Decimal,
    pub investments: Decimal,
    pub crypto: Decimal,
    pub debts: Decimal,
    pub net_worth: Decimal,
    pub low: Option<Decimal>,
    pub high: Option<Decimal>,
    pub do_nothing: Decimal,
    pub real_net_worth: Decimal,
}

/// The central path. `invest_today` caps the first month's investing at the
/// number the app prints for "can invest today" (the smaller one wins).
pub fn project(
    start: &Start,
    months: &[CashMonth],
    a: &Assumptions,
    invest_today: Option<Decimal>,
) -> Vec<Month> {
    let rate = pot_rate(a);
    let infl = monthly(a.inflation);
    let mut out = Vec::new();
    let mut inv = start.investments;
    let mut inv_dn = start.investments;
    let mut cum_invest = Decimal::ZERO;
    // Money held back from investing in month 1 stays in cash, in every month after.
    let mut held = Decimal::ZERO;
    let mut crypto = start.crypto;
    for (i, m) in months.iter().enumerate() {
        let mut to_invest = m.to_invest;
        let mut note = None;
        if i == 0
            && let Some(today) = invest_today
            && today < to_invest
        {
            let today = today.max(Decimal::ZERO);
            held = to_invest - today;
            to_invest = today;
            note = Some(
                "Capped at what you can invest today, so a later dip stays covered.".to_string(),
            );
        }
        let cash = m.cash_end + held;
        cum_invest += to_invest;
        let growth = (inv * Decimal::from_f64(rate).unwrap_or_default()).round_dp(2);
        inv = inv + to_invest + a.payroll + growth;
        let growth_dn = (inv_dn * Decimal::from_f64(rate).unwrap_or_default()).round_dp(2);
        inv_dn = inv_dn + a.payroll + growth_dn;
        crypto = (crypto * Decimal::from_f64(1.0 + monthly(a.crypto)).unwrap_or(Decimal::ONE))
            .round_dp(2);
        let net_worth = cash + inv + crypto - start.debts;
        let do_nothing = cash + cum_invest + inv_dn + crypto - start.debts;
        let real = (net_worth.to_f64().unwrap_or(0.0) / (1.0 + infl).powi(i as i32 + 1)) as f64;
        out.push(Month {
            month: m.month,
            cash,
            to_invest,
            to_invest_note: note,
            payroll: a.payroll,
            growth,
            investments: inv,
            crypto,
            debts: start.debts,
            net_worth,
            low: None,
            high: None,
            do_nothing,
            real_net_worth: dec(real),
        });
    }
    out
}

/// Cash misses (actual minus forecast, month-end cash) per backtest origin,
/// by months ahead. One inner list per origin, index 0 = one month ahead.
pub fn miss_matrix(misses: &[super::backtest::Miss]) -> Vec<Vec<f64>> {
    let mut by_origin: BTreeMap<NaiveDate, Vec<(i64, f64)>> = BTreeMap::new();
    for m in misses.iter().filter(|m| m.line == "month_end") {
        by_origin
            .entry(m.origin)
            .or_default()
            .push((m.ahead, (m.actual - m.forecast).to_f64().unwrap_or(0.0)));
    }
    by_origin
        .into_values()
        .map(|mut v| {
            v.sort_by_key(|(k, _)| *k);
            v.into_iter().map(|(_, x)| x).collect()
        })
        .collect()
}

/// Same input, same bytes: a small seeded generator (SplitMix64).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn unit(&mut self) -> f64 {
        ((self.next() >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    }
    fn normal(&mut self) -> f64 {
        let (u, v) = (self.unit(), self.unit());
        (-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()
    }
}

/// Why there is no range, or None when there is one.
pub fn no_range_reason(origins: usize) -> Option<String> {
    (origins < MIN_ORIGINS).then(|| {
        format!(
            "No range yet: it needs at least {MIN_ORIGINS} past forecasts to learn from, and there are {origins}."
        )
    })
}

/// Fills `low` and `high` (10th and 90th percentile) on every month. Returns
/// false and leaves them empty when there are too few origins.
pub fn add_ranges(
    months: &mut [Month],
    start: &Start,
    a: &Assumptions,
    misses: &[Vec<f64>],
    scale: f64,
) -> bool {
    if misses.len() < MIN_ORIGINS || months.is_empty() {
        return false;
    }
    let h = months.len();
    let mut rng = Rng(SEED);
    let (se, sc) = (a.vol_equity / 12f64.sqrt(), a.vol_crypto / 12f64.sqrt());
    let (ge, gb) = (monthly(a.equity), monthly(a.bonds));
    let rc = 1.0 + monthly(a.crypto);
    let mut samples: Vec<Vec<f64>> = vec![Vec::with_capacity(PATHS); h];
    let cash0 = months
        .iter()
        .map(|m| m.cash.to_f64().unwrap_or(0.0))
        .collect::<Vec<_>>();
    for _ in 0..PATHS {
        let o = &misses[(rng.next() % misses.len() as u64) as usize];
        let mut inv = start.investments.to_f64().unwrap_or(0.0);
        let mut cry = start.crypto.to_f64().unwrap_or(0.0);
        for (t, m) in months.iter().enumerate() {
            let (z1, z2) = (rng.normal(), rng.normal());
            let zc = a.corr * z1 + (1.0 - a.corr * a.corr).sqrt() * z2;
            let r_eq = ((1.0 + ge).ln() - se * se / 2.0 + se * z1).exp() - 1.0;
            let r_cr = (rc.ln() - sc * sc / 2.0 + sc * zc).exp() - 1.0;
            let r_inv = a.equity_share * r_eq + (1.0 - a.equity_share) * gb;
            inv = inv * (1.0 + r_inv)
                + m.to_invest.to_f64().unwrap_or(0.0)
                + m.payroll.to_f64().unwrap_or(0.0);
            cry *= 1.0 + r_cr;
            let miss = match o.get(t) {
                Some(x) => *x,
                None => o.last().map_or(0.0, |x| x * ((t + 1) as f64 / o.len() as f64).sqrt()),
            };
            samples[t].push(cash0[t] + miss + inv + cry - start.debts.to_f64().unwrap_or(0.0));
        }
    }
    for (t, s) in samples.iter_mut().enumerate() {
        s.sort_by(|a, b| a.total_cmp(b));
        let q = |p: f64| s[((p * (s.len() - 1) as f64).round()) as usize];
        let c = months[t].net_worth.to_f64().unwrap_or(0.0);
        let lo = c - (c - q(0.1)).max(0.0) * scale;
        let hi = c + (q(0.9) - c).max(0.0) * scale;
        months[t].low = Some(dec(lo.min(c)));
        months[t].high = Some(dec(hi.max(c)));
    }
    true
}

fn f(d: Decimal) -> Json {
    Json::Float(d.round_dp(2).to_f64().unwrap_or(0.0))
}

fn fo(d: Option<Decimal>) -> Json {
    d.map_or(Json::Null, f)
}

fn s(x: &str) -> Json {
    Json::Str(x.into())
}

fn obj(items: Vec<(&str, Json)>) -> Json {
    Json::Obj(items.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

pub struct Report {
    pub as_of: NaiveDate,
    pub start: Option<Start>,
    pub months: Vec<Month>,
    pub assumptions: Vec<Assumption>,
    pub warnings: Vec<String>,
}

/// Builds the whole report. `opening_cash` is the forecast's opening cash, to
/// show a gap against the net total's cash part.
#[allow(clippy::too_many_arguments)]
pub fn report(
    as_of: NaiveDate,
    start: Option<Start>,
    opening_cash: Option<Decimal>,
    months: &[CashMonth],
    a: &Assumptions,
    invest_today: Option<Decimal>,
    misses: &[Vec<f64>],
    scale: f64,
) -> Report {
    let mut warnings = Vec::new();
    let Some(st) = start else {
        warnings.push("No net total yet: record your balances so the projection has a start.".into());
        return Report { as_of, start: None, months: Vec::new(), assumptions: a.rows.clone(), warnings };
    };
    if months.is_empty() {
        warnings.push("No forecast months, so there is nothing to project.".into());
        return Report { as_of, start: Some(st), months: Vec::new(), assumptions: a.rows.clone(), warnings };
    }
    if let Some(open) = opening_cash {
        let gap = (open - st.cash).abs();
        if gap >= Decimal::ONE {
            warnings.push(format!(
                "The forecast opens with {} cash but your net total counts {}: the cash rows use the forecast, the start uses the net total.",
                open.round_dp(0), st.cash.round_dp(0)
            ));
        }
    }
    if !st.other.is_zero() {
        warnings.push(format!(
            "Not in this forecast: other things you own or owe, worth {} today.",
            crate::net_total::dollars(st.other.to_f64().unwrap_or(0.0))
        ));
    }
    if a.payroll.is_zero() {
        warnings.push("Payroll contributions are not counted, so the forecast may be low.".into());
    }
    let mut ms = project(&st, months, a, invest_today);
    if !add_ranges(&mut ms, &st, a, misses, scale) {
        warnings.push(no_range_reason(misses.len()).unwrap_or_default());
    }
    Report { as_of, start: Some(st), months: ms, assumptions: a.rows.clone(), warnings }
}

impl Report {
    pub fn status(&self) -> &'static str {
        match (&self.start, self.months.is_empty()) {
            (None, _) => "no-net-total",
            (_, true) => "no-forecast",
            _ => "ok",
        }
    }

    /// The `netWorthForecast` object (without `learning`).
    pub fn to_json(&self) -> Json {
        let start = match &self.start {
            Some(st) => obj(vec![
                ("cash", f(st.cash)),
                ("investments", f(st.investments)),
                ("crypto", f(st.crypto)),
                ("debts", f(st.debts)),
                ("netWorth", f(st.net_worth())),
            ]),
            None => Json::Null,
        };
        let months = self
            .months
            .iter()
            .map(|m| {
                obj(vec![
                    ("month", s(&m.month.format("%Y-%m").to_string())),
                    ("cash", f(m.cash)),
                    ("toInvest", f(m.to_invest)),
                    ("toInvestNote", m.to_invest_note.as_deref().map_or(Json::Null, s)),
                    ("payroll", f(m.payroll)),
                    ("growth", f(m.growth)),
                    ("investments", f(m.investments)),
                    ("crypto", f(m.crypto)),
                    ("debts", f(m.debts)),
                    ("netWorth", f(m.net_worth)),
                    ("low", fo(m.low)),
                    ("high", fo(m.high)),
                    ("doNothing", f(m.do_nothing)),
                    ("realNetWorth", f(m.real_net_worth)),
                ])
            })
            .collect();
        let assumptions = self
            .assumptions
            .iter()
            .map(|r| {
                obj(vec![
                    ("id", s(&r.id)),
                    ("label", s(&r.label)),
                    ("value", Json::Float(r.value)),
                    ("low", Json::Float(r.low)),
                    ("high", Json::Float(r.high)),
                    ("unit", s(r.unit)),
                    ("source", s(&r.source)),
                    ("asOf", s(&r.as_of)),
                    ("confidence", s(&r.confidence)),
                    ("changeWhere", s(&r.change_where)),
                ])
            })
            .collect();
        obj(vec![
            ("asOf", s(&self.as_of.to_string())),
            ("status", s(self.status())),
            ("warnings", Json::List(self.warnings.iter().map(|w| s(w)).collect())),
            ("start", start),
            ("months", Json::List(months)),
            ("assumptions", Json::List(assumptions)),
        ])
    }

    /// The text tables for `bin/cashcast forecast`.
    pub fn render(&self) -> String {
        use std::fmt::Write as _;
        let mut o = String::new();
        let money = |d: Decimal| super::model::money(d);
        let _ = writeln!(o, "## Net worth by month\n");
        if self.status() != "ok" {
            for w in &self.warnings {
                let _ = writeln!(o, "- {w}");
            }
            return o;
        }
        let _ = writeln!(
            o,
            "{:9} {:>12} {:>10} {:>10} {:>10} {:>13} {:>10} {:>10} {:>13} {:>25}",
            "Month", "Cash", "To invest", "Payroll", "Growth", "Investments", "Crypto", "Debts", "Net worth", "80 % range"
        );
        for m in &self.months {
            let range = match (m.low, m.high) {
                (Some(l), Some(h)) => format!("{} to {}", money(l), money(h)),
                _ => "no range yet".into(),
            };
            let _ = writeln!(
                o,
                "{} {:>12} {:>10} {:>10} {:>10} {:>13} {:>10} {:>10} {:>13} {:>25}",
                super::model::month_label(m.month),
                money(m.cash),
                money(m.to_invest),
                money(m.payroll),
                money(m.growth),
                money(m.investments),
                money(m.crypto),
                money(m.debts),
                money(m.net_worth),
                range
            );
        }
        if let (Some(st), Some(last)) = (&self.start, self.months.last()) {
            let _ = writeln!(
                o,
                "\nStart: {}. In {}: {}, or {} in today's dollars. If you did not invest the new money and kept it as cash: {}.",
                money(st.net_worth()),
                super::model::month_label(last.month),
                money(last.net_worth),
                money(last.real_net_worth),
                money(last.do_nothing)
            );
        }
        let _ = writeln!(
            o,
            "Investing moves money from cash to investments; it adds nothing to net worth by itself. This is a projection, not a promise."
        );
        for w in &self.warnings {
            let _ = writeln!(o, "- Note: {w}");
        }
        let _ = writeln!(o, "\n## Assumptions\n");
        for r in &self.assumptions {
            let val = match r.unit {
                "ratio" => format!("{:.2}", r.value),
                "per_month" => format!("{:.0}", r.value),
                _ => format!("{:.1} %", r.value * 100.0),
            };
            let span = match r.unit {
                "per_year" if (r.high - r.low).abs() > 1e-12 => {
                    format!(" (range {:.1} % to {:.1} %)", r.low * 100.0, r.high * 100.0)
                }
                _ => String::new(),
            };
            let src = if r.source.is_empty() {
                "no source".to_string()
            } else {
                format!("{}, {}", r.source, r.as_of)
            };
            let _ = writeln!(
                o,
                "- {}: {val}{span}; {}; {src}. Change: {}.",
                r.label, r.confidence, r.change_where
            );
        }
        o
    }
}

/// `interval_scale` from the registry JSON (1.0 when absent or odd).
pub fn interval_scale(registry: Option<&Json>) -> f64 {
    registry
        .and_then(|r| r.get("intervalScale").or_else(|| r.get("interval_scale")))
        .and_then(num)
        .filter(|x| x.is_finite() && *x > 0.0)
        .unwrap_or(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(x: i64) -> Decimal {
        Decimal::new(x, 0)
    }

    fn start() -> Start {
        Start { cash: d(10_000), investments: d(50_000), crypto: d(2_000), debts: d(3_000), other: d(0) }
    }

    fn months(n: u32) -> Vec<CashMonth> {
        (0..n)
            .map(|i| CashMonth {
                month: NaiveDate::from_ymd_opt(2030, 1 + i, 1).unwrap(),
                cash_end: d(10_000 + 500 * i as i64),
                to_invest: d(400),
            })
            .collect()
    }

    fn assume(payroll: Option<Decimal>) -> Assumptions {
        assumptions(&Json::Obj(vec![]), "growth", payroll)
    }

    #[test]
    fn identity_holds_every_month() {
        let ms = project(&start(), &months(6), &assume(Some(d(300))), None);
        for m in &ms {
            assert_eq!(m.net_worth, m.cash + m.investments + m.crypto - m.debts);
        }
    }

    #[test]
    fn investing_adds_nothing_to_net_worth() {
        let a = assume(None);
        let base = months(3);
        let mut none = base.clone();
        // Same total money, but month 1 keeps its 400 as cash instead.
        none[0].to_invest = d(0);
        none[0].cash_end += d(400);
        for m in none.iter_mut().skip(1) {
            m.cash_end += d(400);
        }
        let with = project(&start(), &base, &a, None);
        let without = project(&start(), &none, &a, None);
        // Month 1: growth is on the opening pot only, so net worth is identical.
        assert_eq!(with[0].net_worth, without[0].net_worth);
        assert_eq!(with[0].investments - without[0].investments, d(400));
        assert_eq!(without[0].cash - with[0].cash, d(400));
    }

    #[test]
    fn invest_today_cap_keeps_net_worth() {
        let a = assume(None);
        let free = project(&start(), &months(3), &a, None);
        let capped = project(&start(), &months(3), &a, Some(d(100)));
        assert_eq!(capped[0].to_invest, d(100));
        assert!(capped[0].to_invest_note.is_some());
        assert_eq!(capped[0].net_worth, free[0].net_worth);
    }

    #[test]
    fn same_input_same_bytes() {
        let run = || {
            let a = assume(None);
            let st = start();
            let mut ms = project(&st, &months(6), &a, None);
            let misses: Vec<Vec<f64>> = (0..8).map(|i| vec![100.0 * i as f64, -50.0 * i as f64, 20.0]).collect();
            assert!(add_ranges(&mut ms, &st, &a, &misses, 1.0));
            crate::core::pyjson::dumps(
                &Report { as_of: ms[0].month, start: Some(st), months: ms, assumptions: a.rows.clone(), warnings: vec![] }.to_json(),
                Some(1),
                false,
            )
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn too_few_origins_no_range() {
        let a = assume(None);
        let st = start();
        let mut ms = project(&st, &months(3), &a, None);
        assert!(!add_ranges(&mut ms, &st, &a, &vec![vec![1.0]; MIN_ORIGINS - 1], 1.0));
        assert!(ms.iter().all(|m| m.low.is_none() && m.high.is_none()));
        assert!(no_range_reason(2).unwrap().contains("No range yet"));
    }

    #[test]
    fn range_brackets_the_central_path_and_scale_widens_it() {
        let a = assume(None);
        let st = start();
        let misses: Vec<Vec<f64>> = (0..8).map(|i| vec![200.0 * (i as f64 - 4.0); 3]).collect();
        let mut one = project(&st, &months(3), &a, None);
        let mut two = one.clone();
        add_ranges(&mut one, &st, &a, &misses, 1.0);
        add_ranges(&mut two, &st, &a, &misses, 2.0);
        for (x, y) in one.iter().zip(&two) {
            assert!(x.low.unwrap() <= x.net_worth && x.net_worth <= x.high.unwrap());
            assert!(y.high.unwrap() - y.low.unwrap() > x.high.unwrap() - x.low.unwrap());
        }
    }

    #[test]
    fn missing_net_total_and_forecast() {
        let a = assume(None);
        let r = report(NaiveDate::from_ymd_opt(2030, 1, 15).unwrap(), None, None, &months(2), &a, None, &[], 1.0);
        assert_eq!(r.status(), "no-net-total");
        assert!(r.months.is_empty());
        let r = report(NaiveDate::from_ymd_opt(2030, 1, 15).unwrap(), Some(start()), None, &[], &a, None, &[], 1.0);
        assert_eq!(r.status(), "no-forecast");
    }

    #[test]
    fn missing_payroll_is_zero_and_visible() {
        let a = assume(None);
        assert!(a.payroll.is_zero());
        let r = report(NaiveDate::from_ymd_opt(2030, 1, 15).unwrap(), Some(start()), None, &months(2), &a, None, &[], 1.0);
        assert!(r.warnings.iter().any(|w| w.contains("Payroll contributions are not counted")));
        assert!(r.assumptions.iter().any(|x| x.id == "payroll-contributions" && x.label.contains("not counted")));
    }

    #[test]
    fn other_parts_stay_out_of_net_worth_with_a_warning() {
        let mut st = start();
        let with_other = Start { other: d(250_000), ..st.clone() };
        let day = NaiveDate::from_ymd_opt(2030, 1, 15).unwrap();
        let a = assume(None);
        let r = report(day, Some(with_other.clone()), None, &months(2), &a, None, &[], 1.0);
        let base = report(day, Some(st.clone()), None, &months(2), &a, None, &[], 1.0);
        assert_eq!(r.months[1].net_worth, base.months[1].net_worth);
        assert_eq!(with_other.net_worth(), st.net_worth());
        assert!(r.warnings.iter().any(|w| w
            == "Not in this forecast: other things you own or owe, worth $250,000 today."));
        st.other = d(0);
        assert!(!base.warnings.iter().any(|w| w.starts_with("Not in this forecast")));
    }

    #[test]
    fn kinds_become_a_start() {
        let k: BTreeMap<String, f64> = [("cash", 5.5), ("investment", 10.0), ("crypto", 1.0), ("debt", -4.0), ("other", 9.0)]
            .into_iter()
            .map(|(a, b)| (a.to_string(), b))
            .collect();
        let st = Start::from_kinds(&k);
        assert_eq!(st.debts, d(4));
        assert_eq!(st.net_worth(), Decimal::new(125, 1) + Decimal::ZERO);
        assert_eq!(st.other, d(9));
    }

    #[test]
    fn user_fact_overrides_by_id() {
        let ev = crate::core::pyjson::loads(
            r#"{"facts":[{"id":"pag-equity","value":0.05,"source":"x","as_of":"2030-01-01","confidence":"verified"},{"id":"etf-mers","value":0.0}]}"#,
        )
        .unwrap();
        let a = assumptions(&ev, "growth", None);
        assert!((a.equity - 0.05).abs() < 1e-12);
    }

    #[test]
    fn canary_never_reaches_the_output() {
        let r = report(NaiveDate::from_ymd_opt(2030, 1, 15).unwrap(), Some(start()), None, &months(2), &assume(None), None, &[], 1.0);
        let text = r.render() + &crate::core::pyjson::dumps(&r.to_json(), Some(1), false);
        assert!(!text.contains("CANARY"));
    }
}
