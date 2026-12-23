//! Net worth by month: pure functions, no file access.
//!
//! Design: docs/plans/2026-12-22-net-worth-forecast.md.
//! - `net_worth = cash + investments + crypto - debts`, exact to the cent.
//! - Investing moves money from cash to investments: it adds 0 to net worth.
//! - The 80 % range is a seeded Monte Carlo (fixed seed, no clock).
//! - Growth is nominal (before tax). The first month counts only the days left.

use crate::core::pyjson::Json;
use chrono::{Datelike, NaiveDate};
use rust_decimal::Decimal;
use rust_decimal::prelude::{FromPrimitive, ToPrimitive};
use std::collections::BTreeMap;

/// Backtest origins needed before a range is shown.
pub const MIN_ORIGINS: usize = 6;
pub const PATHS: usize = 10_000;
const SEED: u64 = 0x5EED_CA5C_A57D_2026;
/// Balances older than this many days get a warning.
pub const STALE_DAYS: i64 = 7;
pub const RANGE_NOTE: &str =
    "The range comes from past forecast misses and market swings. It is not a guarantee.";
pub const DO_NOTHING_NOTE: &str = "New money kept as cash, before cash interest.";

/// Where the money stands today, by part. `debts` is the amount owed; it is
/// negative when the cards hold a credit.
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

/// One reading behind the net total, to say what is old or rough.
#[derive(Debug, Clone, Default)]
pub struct ItemView {
    pub kind: String,
    pub as_of: Option<NaiveDate>,
    /// Valued at what was paid, not at market.
    pub at_cost: bool,
    /// From a `fetch.monthly` service: old only after 35 days.
    pub monthly: bool,
    pub label: String,
}

/// What the net total says besides its numbers.
#[derive(Debug, Clone, Default)]
pub struct Context {
    pub missing: Vec<String>,
    pub items: Vec<ItemView>,
    /// Why the cash forecast did not run, in the app's words.
    pub blocked: Vec<String>,
}

/// The net total as the forecast needs it: parts and what is missing.
pub struct NetTotalView {
    pub kinds: BTreeMap<String, f64>,
    pub context: Context,
}

impl NetTotalView {
    /// From the net total report JSON (`by_kind`, `items`, `missing`).
    pub fn from_json(nd: &Json) -> Option<NetTotalView> {
        let Some(Json::Obj(kinds)) = nd.get("by_kind") else {
            return None;
        };
        let kinds = kinds
            .iter()
            .filter_map(|(k, v)| num(v).map(|x| (k.clone(), x)))
            .collect();
        let items = match nd.get("items") {
            Some(Json::List(l)) => l
                .iter()
                .map(|i| {
                    let text = |k: &str| i.get(k).map(Json::py_str).unwrap_or_default();
                    let when = text("as_of");
                    ItemView {
                        kind: text("kind"),
                        as_of: NaiveDate::parse_from_str(when.get(..10).unwrap_or(&when), "%Y-%m-%d")
                            .ok(),
                        at_cost: text("source") == "cost" || text("basis") == "cost",
                        monthly: i.get("monthly").is_some_and(Json::truthy),
                        label: text("label"),
                    }
                })
                .collect(),
            _ => Vec::new(),
        };
        let missing = match nd.get("missing") {
            Some(Json::List(l)) => l.iter().map(Json::py_str).collect(),
            _ => Vec::new(),
        };
        Some(NetTotalView {
            kinds,
            context: Context {
                missing,
                items,
                blocked: Vec::new(),
            },
        })
    }
}

/// One forecast month: cash at month end (after investing) and what goes in.
#[derive(Debug, Clone)]
pub struct CashMonth {
    pub month: NaiveDate,
    pub cash_end: Decimal,
    pub to_invest: Decimal,
    /// Share of the month's payroll contributions still ahead: the cheques left over the
    /// cheques in the month (1 for a whole month).
    pub pay_share: Decimal,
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
    /// Stocks, a year, nominal, after the fund fee.
    pub equity: f64,
    /// Bonds, a year, nominal, after the fund fee.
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
    /// Part of the first month still ahead (days left over days in the month).
    pub first_fraction: f64,
    pub rows: Vec<Assumption>,
    pub warnings: Vec<String>,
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

/// Share of investments in stocks for the owner's risk word, and whether the
/// word is one we know.
pub fn equity_share(risk: &str) -> (f64, bool) {
    match risk {
        "conservative" => (0.4, true),
        "balanced" => (0.6, true),
        "all-equity" => (1.0, true),
        "growth" => (0.8, true),
        _ => (0.8, false),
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
    let (share, known) = equity_share(risk);
    let mut warnings = Vec::new();
    if !known {
        warnings.push(format!(
            "Unknown risk level \"{risk}\": the projection uses the growth mix (80 % stocks)."
        ));
    }
    // The fund fee comes off the whole pot, stocks and bonds alike.
    let equity = eq.value - fee.value;
    let bonds = bond.value - fee.value;
    let file = |entry: &str| {
        format!("Your own facts file (knowledge/invest_evidence.toml), entry \"{entry}\"")
    };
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
    let p = payroll_amt.to_f64().unwrap_or(0.0);
    let rows = vec![
        row("pag-equity", "Stocks grow a year (nominal, before tax and fund fee)", eq.value, eq.value - band, eq.value + band, "per_year", &eq, file("Stocks grow")),
        row("pag-fixed-income", "Bonds grow a year (nominal, before tax and fund fee)", bond.value, bond.value - band, bond.value + band, "per_year", &bond, file("Bonds grow")),
        row("etf-mers", "Fund fee a year (taken from stocks and bonds)", fee.value, fee.value, fee.value, "per_year", &fee, file("Fund fees")),
        row(
            "equity-share",
            "Share of investments in stocks",
            share,
            share,
            share,
            "ratio",
            &none,
            "Your profile.toml: the risk level in your goals".into(),
        ),
        row(
            "crypto-growth",
            "Crypto grows a year (no evidence for a number, so 0 %)",
            0.0,
            -0.5,
            0.5,
            "per_year",
            &none,
            "Not changeable yet".into(),
        ),
        row(
            "cash-interest",
            "Cash earns a year (not counted, so the figure is not too rosy)",
            0.0,
            0.0,
            cash.value,
            "per_year",
            &cash,
            file("Cash and short-term deposits"),
        ),
        row("vol-equity", "Stocks swing a year (sets the range)", ve.value, ve.value, ve.value, "per_year", &ve, file("Stocks swing")),
        row("vol-crypto", "Crypto swings a year (sets the range)", vc.value, vc.value, vc.value, "per_year", &vc, file("Crypto swings")),
        row("corr-equity-crypto", "Stocks and crypto move together", co.value, co.value, co.value, "ratio", &co, file("Stocks and crypto move together")),
        row("pag-inflation", "Prices rise a year (for today's dollars)", infl.value, infl.value - band, infl.value + band, "per_year", &infl, file("Prices rise")),
        row(
            "fx-flat",
            "The US dollar rate is held flat (no currency change is projected)",
            0.0,
            0.0,
            0.0,
            "per_year",
            &none,
            "Not changeable yet".into(),
        ),
        Assumption {
            id: "payroll-contributions".into(),
            label: if payroll_amt.is_zero() {
                "Payroll contributions a month (not counted, so the forecast may be low)".into()
            } else {
                "Payroll contributions a month".into()
            },
            value: p,
            low: p,
            high: p,
            unit: "per_month",
            source: String::new(),
            as_of: String::new(),
            confidence: if payroll.is_some() { "estimate" } else { "heuristic" }.into(),
            change_where: "Your cashcast.toml, forecast section: monthly payroll contributions".into(),
        },
    ];
    Assumptions {
        equity,
        bonds,
        crypto: 0.0,
        vol_equity: ve.value,
        vol_crypto: vc.value,
        corr: co.value.clamp(-0.99, 0.99),
        inflation: infl.value,
        equity_share: share,
        payroll: payroll_amt,
        first_fraction: 1.0,
        rows,
        warnings,
    }
}

impl Assumptions {
    /// Adds what the forecast assumes for spending, pay and extra income, and warns when
    /// the spending setting is far from your last 12 months.
    pub fn add_spending(&mut self, f: &super::spending_check::SpendingFacts, today: NaiveDate) {
        use super::spending_check::differs;
        let num = |d: Decimal| d.to_f64().unwrap_or(0.0);
        let day = today.to_string();
        let row = |id: &str, label: &str, v: f64, lo: f64, hi: f64, unit, source: String, w: &str| Assumption {
            id: id.into(),
            label: label.into(),
            value: v,
            low: lo,
            high: hi,
            unit,
            source,
            as_of: day.clone(),
            confidence: "estimate".into(),
            change_where: w.into(),
        };
        let (used, avg, typical) = (num(f.used), num(f.last12), num(f.typical));
        use super::spending_check::Decider;
        let setting = match f.decider {
            Decider::Setting => "Your cashcast.toml, forecast section: the monthly spending baseline",
            Decider::Method => "Your cashcast.toml, forecast section: the spending method",
            Decider::Mixed => "Your cashcast.toml, forecast section: the spending method and the monthly spending baseline",
        };
        self.rows.push(row(
            "spending-month",
            "Spending a month in the forecast (the range runs to your 12-month average)",
            used,
            used.min(avg),
            used.max(avg),
            "per_month",
            f.source.clone(),
            setting,
        ));
        self.rows.push(row(
            "spending-last-12",
            "Your spending a month, the average of the last 12 months",
            avg,
            avg,
            avg,
            "per_month",
            if f.skipped.is_zero() {
                "your imported spending".into()
            } else {
                format!(
                    "your imported spending, without the categories your forecast skips ({} a month)",
                    crate::net_total::dollars(num(f.skipped))
                )
            },
            "Your imported exports: run `bin/cashcast import`",
        ));
        self.rows.push(row(
            "spending-typical",
            "Your usual month, without unusual costs (not a plan: unusual costs come back)",
            typical,
            typical,
            typical,
            "per_month",
            "your imported spending, without months far above a category's usual month".into(),
            "Your imported exports: run `bin/cashcast import`",
        ));
        self.rows.push(row(
            "spending-unusual",
            &format!("Unusual costs a month (they came up in {} of 12 months)", f.unusual_months),
            num(f.unusual_per_month),
            num(f.unusual_per_month),
            num(f.unusual_per_month),
            "per_month",
            "your imported spending, the months left out of the usual month".into(),
            "Your imported exports: run `bin/cashcast import`",
        ));
        self.rows.push(row(
            "pay-per-cheque",
            "Pay per cheque, after tax",
            num(f.pay_per_cheque),
            num(f.pay_per_cheque),
            num(f.pay_per_cheque),
            "per_cheque",
            "your pay setting".into(),
            "Your cashcast.toml, pay section: net pay per cheque",
        ));
        self.rows.push(row(
            "cheques-year",
            "Cheques a year",
            num(f.cheques_year),
            num(f.cheques_year),
            num(f.cheques_year),
            "count",
            "your pay schedule".into(),
            "Your cashcast.toml, pay section: the schedule and the first payday",
        ));
        self.rows.push(row(
            "extra-income-year",
            "Extra income a year (bonuses, refunds and the like)",
            num(f.extra_income_year),
            num(f.extra_income_year),
            num(f.extra_income_year),
            "per_year_dollars",
            "your extra income lines".into(),
            "Your cashcast.toml, extra income section",
        ));
        if f.unusual_months >= 4 {
            self.warnings.push(format!(
                "Unusual costs came up in {} of 12 months, about {} a month. Plan for them.",
                f.unusual_months,
                crate::net_total::dollars(num(f.unusual_per_month))
            ));
        }
        if differs(f.used, f.last12) {
            self.warnings.push(format!(
                "The forecast uses {} a month for spending; your last 12 months averaged {}.",
                crate::net_total::dollars(used),
                crate::net_total::dollars(avg)
            ));
        }
    }
}

/// Growth over `part` of a month for a yearly rate: `(1 + y)^(part/12) - 1`.
/// A yearly rate at or below -100 % is clamped, so the result stays real.
pub fn monthly_part(yearly: f64, part: f64) -> f64 {
    (1.0 + yearly).max(1e-9).powf(part / 12.0) - 1.0
}

/// Monthly rate for a yearly one: `(1 + y)^(1/12) - 1`.
pub fn monthly(yearly: f64) -> f64 {
    monthly_part(yearly, 1.0)
}

/// Growth of the investment pot over `part` of a month (stocks and bonds, rebalanced).
fn pot_rate(a: &Assumptions, part: f64) -> f64 {
    a.equity_share * monthly_part(a.equity, part)
        + (1.0 - a.equity_share) * monthly_part(a.bonds, part)
}

/// Part of the first forecast month still ahead on `today`: days left over
/// days in the month (on the 22nd of a 31-day month, 9 of 31). 1.0 when the
/// first month is a later one.
pub fn first_fraction(today: NaiveDate, first: NaiveDate) -> f64 {
    if (today.year(), today.month()) != (first.year(), first.month()) {
        return 1.0;
    }
    let next = if today.month() == 12 {
        NaiveDate::from_ymd_opt(today.year() + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(today.year(), today.month() + 1, 1)
    };
    let dim = next
        .and_then(|n| n.pred_opt())
        .map_or(30, |d| d.day()) as f64;
    ((dim - today.day() as f64) / dim).clamp(0.0, 1.0)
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
    /// Words for the debts column when the cards hold a credit.
    pub debts_note: Option<String>,
    pub net_worth: Decimal,
    pub low: Option<Decimal>,
    pub high: Option<Decimal>,
    pub do_nothing: Decimal,
    pub real_net_worth: Decimal,
}

fn debts_note(debts: Decimal) -> Option<String> {
    (debts < Decimal::ZERO).then(|| {
        format!("${:.2} owed to you", (-debts).to_f64().unwrap_or(0.0))
    })
}

/// The central path. `invest_today` caps the first month's investing at the
/// number the app prints for "can invest today" (the smaller one wins).
pub fn project(
    start: &Start,
    months: &[CashMonth],
    a: &Assumptions,
    invest_today: Option<Decimal>,
) -> Vec<Month> {
    let infl = monthly(a.inflation);
    let mut out = Vec::new();
    let mut inv = start.investments;
    let mut inv_dn = start.investments;
    let mut cum_invest = Decimal::ZERO;
    // Money held back from investing in month 1 stays in cash, in every month after.
    let mut held = Decimal::ZERO;
    let mut crypto = start.crypto;
    for (i, m) in months.iter().enumerate() {
        let part = if i == 0 { a.first_fraction } else { 1.0 };
        let rate = Decimal::from_f64(pot_rate(a, part)).unwrap_or_default();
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
        let growth = (inv * rate).round_dp(2);
        // Contributions come out of each cheque: a part month has only the ones still ahead.
        let payroll = (a.payroll * m.pay_share).round_dp(2);
        inv = inv + to_invest + payroll + growth;
        let growth_dn = (inv_dn * rate).round_dp(2);
        inv_dn = inv_dn + payroll + growth_dn;
        let cr = 1.0 + monthly_part(a.crypto, part);
        crypto = (crypto * Decimal::from_f64(cr).unwrap_or(Decimal::ONE)).round_dp(2);
        let net_worth = cash + inv + crypto - start.debts;
        let do_nothing = cash + cum_invest + inv_dn + crypto - start.debts;
        let elapsed = a.first_fraction + i as f64;
        let real = net_worth.to_f64().unwrap_or(0.0) / (1.0 + infl).powf(elapsed);
        out.push(Month {
            month: m.month,
            cash,
            to_invest,
            to_invest_note: note,
            payroll,
            growth,
            investments: inv,
            crypto,
            debts: start.debts,
            debts_note: debts_note(start.debts),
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
/// indexed by months ahead: index 0 is one month ahead. A month an origin has
/// no miss for holds NaN, so a gap never shifts the later misses.
pub fn miss_matrix(misses: &[super::backtest::Miss]) -> Vec<Vec<f64>> {
    let mut by_origin: BTreeMap<NaiveDate, Vec<(usize, f64)>> = BTreeMap::new();
    for m in misses.iter().filter(|m| m.line == "month_end") {
        if m.ahead < 1 {
            continue;
        }
        by_origin
            .entry(m.origin)
            .or_default()
            .push((m.ahead as usize, (m.actual - m.forecast).to_f64().unwrap_or(0.0)));
    }
    by_origin
        .into_values()
        .map(|v| {
            let top = v.iter().map(|(k, _)| *k).max().unwrap_or(0);
            let mut row = vec![f64::NAN; top];
            for (k, x) in v {
                row[k - 1] = x;
            }
            row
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

/// The miss at month `t` ahead for one origin: its own value, else the last
/// one it has, widened by the square root of the distance.
fn miss_at(o: &[f64], t: usize) -> f64 {
    match o.get(t) {
        Some(x) if x.is_finite() => *x,
        _ => match o.iter().take(t.min(o.len())).rposition(|x| x.is_finite()) {
            Some(k) => o[k] * (((t + 1) as f64) / ((k + 1) as f64)).sqrt(),
            None => 0.0,
        },
    }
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
    let mut samples: Vec<Vec<f64>> = vec![Vec::with_capacity(PATHS); h];
    let cash0 = months
        .iter()
        .map(|m| m.cash.to_f64().unwrap_or(0.0))
        .collect::<Vec<_>>();
    let debts = start.debts.to_f64().unwrap_or(0.0);
    for _ in 0..PATHS {
        let o = &misses[(rng.next() % misses.len() as u64) as usize];
        let mut inv = start.investments.to_f64().unwrap_or(0.0);
        let mut cry = start.crypto.to_f64().unwrap_or(0.0);
        for (t, m) in months.iter().enumerate() {
            let part = if t == 0 { a.first_fraction } else { 1.0 };
            let se = a.vol_equity * (part / 12.0).sqrt();
            let sc = a.vol_crypto * (part / 12.0).sqrt();
            let ge = monthly_part(a.equity, part);
            let gb = monthly_part(a.bonds, part);
            let gc = 1.0 + monthly_part(a.crypto, part);
            let (z1, z2) = (rng.normal(), rng.normal());
            let zc = a.corr * z1 + (1.0 - a.corr * a.corr).sqrt() * z2;
            let r_eq = ((1.0 + ge).ln() - se * se / 2.0 + se * z1).exp() - 1.0;
            let r_cr = (gc.ln() - sc * sc / 2.0 + sc * zc).exp() - 1.0;
            let r_inv = a.equity_share * r_eq + (1.0 - a.equity_share) * gb;
            inv = inv * (1.0 + r_inv)
                + m.to_invest.to_f64().unwrap_or(0.0)
                + m.payroll.to_f64().unwrap_or(0.0);
            cry *= 1.0 + r_cr;
            samples[t].push(cash0[t] + miss_at(o, t) + inv + cry - debts);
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

fn so(x: &Option<String>) -> Json {
    x.as_deref().map_or(Json::Null, s)
}

fn obj(items: Vec<(&str, Json)>) -> Json {
    Json::Obj(items.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn rounded(x: f64) -> Json {
    Json::Float((x * 1e6).round() / 1e6)
}

pub struct Report {
    pub as_of: NaiveDate,
    pub start: Option<Start>,
    pub months: Vec<Month>,
    pub assumptions: Vec<Assumption>,
    pub warnings: Vec<String>,
    /// With spending at the 12-month average: that average a month, and the net worth in
    /// the last forecast month. Set only when the setting is more than 10 % away from it.
    pub if_spending_as_last_year: Option<(Decimal, Decimal)>,
    /// Unusual costs left out of your usual month: category label and month.
    /// Private output only: the snapshot on disk does not keep it.
    pub spending_left_out: Vec<(String, NaiveDate)>,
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
    ctx: &Context,
) -> Report {
    let mut warnings = Vec::new();
    let Some(st) = start else {
        warnings.push("No net total yet: record your balances so the projection has a start.".into());
        return Report::new(as_of, None, Vec::new(), a.rows.clone(), warnings);
    };
    warnings.extend(a.warnings.iter().cloned());
    for m in &ctx.missing {
        warnings.push(format!("Not counted in your net total yet: {m}."));
    }
    if st.investments.is_zero() {
        warnings.push("No investments are recorded, so none are projected.".into());
    }
    if ctx.items.iter().any(|i| i.kind == "investment" && i.at_cost) {
        warnings.push("Some investments are valued at what you paid, not at market value.".into());
    }
    let counted = ["cash", "investment", "crypto", "debt"];
    // A monthly value stands until it is stale; its date is still shown.
    let kept = |i: &ItemView| {
        i.monthly
            && i.as_of
                .is_some_and(|d| (as_of - d).num_days() <= crate::tasks::monthly::STALE_DAYS)
    };
    let monthly: Vec<String> = ctx
        .items
        .iter()
        .filter(|i| counted.contains(&i.kind.as_str()) && kept(i))
        .filter_map(|i| {
            let day = i.as_of?;
            ((as_of - day).num_days() > STALE_DAYS).then(|| format!("{} ({day})", i.label))
        })
        .collect();
    if !monthly.is_empty() {
        warnings.push(format!(
            "Downloaded monthly, not read this week: {}.",
            monthly.join(", ")
        ));
    }
    if let Some(oldest) = ctx
        .items
        .iter()
        .filter(|i| counted.contains(&i.kind.as_str()) && !kept(i))
        .filter_map(|i| i.as_of)
        .min()
        && (as_of - oldest).num_days() > STALE_DAYS
    {
        warnings.push(format!(
            "Your oldest balance is {} days old ({oldest}). Record fresh balances.",
            (as_of - oldest).num_days()
        ));
    }
    if !st.other.is_zero() {
        warnings.push(format!(
            "Not in this forecast: other things you own or owe, worth {} today.",
            crate::net_total::dollars(st.other.to_f64().unwrap_or(0.0))
        ));
    }
    if months.is_empty() {
        if ctx.blocked.is_empty() {
            warnings.push("No forecast months, so there is nothing to project.".into());
        } else {
            warnings.extend(ctx.blocked.iter().cloned());
        }
        return Report::new(as_of, Some(st), Vec::new(), a.rows.clone(), warnings);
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
    if a.payroll.is_zero() {
        warnings.push("Payroll contributions are not counted, so the forecast may be low.".into());
    }
    let mut a = a.clone();
    a.first_fraction = first_fraction(as_of, months[0].month);
    let mut ms = project(&st, months, &a, invest_today);
    if !add_ranges(&mut ms, &st, &a, misses, scale) {
        warnings.push(no_range_reason(misses.len()).unwrap_or_default());
    }
    Report::new(as_of, Some(st), ms, a.rows.clone(), warnings)
}

impl Report {
    fn new(
        as_of: NaiveDate,
        start: Option<Start>,
        months: Vec<Month>,
        assumptions: Vec<Assumption>,
        warnings: Vec<String>,
    ) -> Report {
        Report {
            as_of,
            start,
            months,
            assumptions,
            warnings,
            if_spending_as_last_year: None,
            spending_left_out: Vec::new(),
        }
    }

    /// Adds the spending scenario and the unusual costs, from one forecast run.
    pub fn with_spending(
        mut self,
        scenario: Option<&Report>,
        facts: &super::spending_check::SpendingFacts,
    ) -> Report {
        self.spending_left_out = facts.left_out.clone();
        self.if_spending_as_last_year = scenario
            .and_then(|s| s.months.last())
            .map(|m| (facts.last12, m.net_worth));
        self
    }

    /// No projection, only the reason: the plan it starts from could not run.
    pub fn unavailable(as_of: NaiveDate, reason: &str) -> Report {
        Report::new(
            as_of,
            None,
            Vec::new(),
            Vec::new(),
            vec![format!("Net worth by month needs your plan, and it could not run: {reason}.")],
        )
    }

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
                ("debtsNote", so(&debts_note(st.debts))),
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
                    ("toInvestNote", so(&m.to_invest_note)),
                    ("payroll", f(m.payroll)),
                    ("growth", f(m.growth)),
                    ("investments", f(m.investments)),
                    ("crypto", f(m.crypto)),
                    ("debts", f(m.debts)),
                    ("debtsNote", so(&m.debts_note)),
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
                    ("value", rounded(r.value)),
                    ("low", rounded(r.low)),
                    ("high", rounded(r.high)),
                    ("unit", s(r.unit)),
                    ("source", s(&r.source)),
                    ("asOf", s(&r.as_of)),
                    ("confidence", s(&r.confidence)),
                    ("changeWhere", s(&r.change_where)),
                ])
            })
            .collect();
        let mut items = vec![
            ("asOf", s(&self.as_of.to_string())),
            ("status", s(self.status())),
            ("warnings", Json::List(self.warnings.iter().map(|w| s(w)).collect())),
            ("rangeNote", s(RANGE_NOTE)),
            ("doNothingNote", s(DO_NOTHING_NOTE)),
            ("start", start),
            ("months", Json::List(months)),
            ("assumptions", Json::List(assumptions)),
        ];
        if let Some((_, nw)) = self.if_spending_as_last_year {
            items.push(("ifSpendingAsLastYear", f(nw)));
        }
        if !self.spending_left_out.is_empty() {
            let left = self
                .spending_left_out
                .iter()
                .map(|(label, month)| {
                    obj(vec![
                        ("label", s(label)),
                        ("month", s(&month.format("%Y-%m").to_string())),
                    ])
                })
                .collect();
            items.push(("spendingLeftOut", Json::List(left)));
        }
        obj(items)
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
            let debts = m.debts_note.clone().unwrap_or_else(|| money(m.debts));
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
                debts,
                money(m.net_worth),
                range
            );
        }
        if let (Some(st), Some(last)) = (&self.start, self.months.last()) {
            let _ = writeln!(
                o,
                "\nStart: {}. In {}: {}, or {} in today's dollars. {} {}",
                money(st.net_worth()),
                super::model::month_label(last.month),
                money(last.net_worth),
                money(last.real_net_worth),
                DO_NOTHING_NOTE.trim_end_matches('.'),
                format_args!("gives {}.", money(last.do_nothing))
            );
        }
        if let (Some((avg, nw)), Some(last)) = (self.if_spending_as_last_year, self.months.last()) {
            let _ = writeln!(
                o,
                "If spending matched your last 12 months ({} a month), net worth in {} would be {}.",
                money(avg),
                super::model::month_label(last.month),
                money(nw)
            );
        }
        let _ = writeln!(
            o,
            "Investing moves money from cash to investments; it adds nothing to net worth by itself. This is a projection, not a promise. {RANGE_NOTE}"
        );
        for w in &self.warnings {
            let _ = writeln!(o, "- Note: {w}");
        }
        let _ = writeln!(o, "\n## Assumptions\n");
        for r in &self.assumptions {
            let val = match r.unit {
                "ratio" => format!("{:.2}", r.value),
                "per_month" | "per_cheque" | "per_year_dollars" => format!("${:.0}", r.value),
                "count" => format!("{:.1}", r.value),
                _ => format!("{:.2} %", r.value * 100.0),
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
                "- {}: {val}{span}; {}; {src}. Change it in: {}.",
                r.label, r.confidence, r.change_where
            );
        }
        if !self.spending_left_out.is_empty() {
            let list: Vec<String> = self
                .spending_left_out
                .iter()
                .map(|(label, month)| format!("{label} ({})", super::model::month_label(*month)))
                .collect();
            let _ = writeln!(o, "- Unusual costs left out of your usual month: {}.", list.join(", "));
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
                pay_share: Decimal::ONE,
            })
            .collect()
    }

    fn assume(payroll: Option<Decimal>) -> Assumptions {
        assumptions(&Json::Obj(vec![]), "growth", payroll)
    }

    fn day() -> NaiveDate {
        NaiveDate::from_ymd_opt(2029, 12, 15).unwrap()
    }

    fn rep(st: Option<Start>, ms: &[CashMonth], a: &Assumptions, ctx: &Context) -> Report {
        report(day(), st, None, ms, a, None, &[], 1.0, ctx)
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
        none[0].to_invest = d(0);
        none[0].cash_end += d(400);
        for m in none.iter_mut().skip(1) {
            m.cash_end += d(400);
        }
        let with = project(&start(), &base, &a, None);
        let without = project(&start(), &none, &a, None);
        assert_eq!(with[0].net_worth, without[0].net_worth);
        assert_eq!(with[0].investments - without[0].investments, d(400));
        assert_eq!(without[0].cash - with[0].cash, d(400));
    }

    /// A part month has only the payroll contributions still ahead (the cheques left over
    /// the cheques in the month), and every later month is whole.
    #[test]
    fn first_month_payroll_counts_only_the_cheques_still_ahead() {
        let a = assume(Some(d(600)));
        let whole = project(&start(), &months(3), &a, None);
        let mut part_months = months(3);
        part_months[0].pay_share = Decimal::ONE / Decimal::from(3); // 1 cheque of 3 is ahead
        let part = project(&start(), &part_months, &a, None);
        assert_eq!((whole[0].payroll, part[0].payroll), (d(600), d(200)));
        assert_eq!((part[1].payroll, part[2].payroll), (d(600), d(600)));
        assert!(part[0].investments < whole[0].investments);
        for m in &part {
            assert_eq!(m.net_worth, m.cash + m.investments + m.crypto - m.debts);
        }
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
                &Report::new(ms[0].month, Some(st), ms, a.rows.clone(), vec![]).to_json(),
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
    fn missing_net_total_says_so() {
        let r = rep(None, &months(2), &assume(None), &Context::default());
        assert_eq!(r.status(), "no-net-total");
        assert!(r.months.is_empty());
    }

    #[test]
    fn a_blocked_forecast_keeps_the_start_and_gives_the_reason() {
        let ctx = Context { blocked: vec!["The forecast needs answers first: floor.".into()], ..Context::default() };
        let r = rep(Some(start()), &[], &assume(None), &ctx);
        assert_eq!(r.status(), "no-forecast");
        assert!(r.start.is_some());
        assert!(r.warnings.iter().any(|w| w.contains("needs answers first")));
        assert!(!r.warnings.iter().any(|w| w.contains("No net total yet")));
    }

    #[test]
    fn missing_data_is_never_silent() {
        let mut st = start();
        st.investments = d(0);
        let old = NaiveDate::from_ymd_opt(2029, 11, 1).unwrap();
        let ctx = Context {
            missing: vec!["Wealthsimple".into()],
            items: vec![
                ItemView { kind: "cash".into(), as_of: Some(old), ..ItemView::default() },
                ItemView { kind: "investment".into(), as_of: Some(day()), at_cost: true, ..ItemView::default() },
            ],
            blocked: vec![],
        };
        let r = rep(Some(st), &months(2), &assume(None), &ctx);
        let all = r.warnings.join("\n");
        assert!(all.contains("Wealthsimple"), "{all}");
        assert!(all.contains("No investments are recorded"), "{all}");
        assert!(all.contains("valued at what you paid"), "{all}");
        assert!(all.contains("oldest balance is 44 days old"), "{all}");
    }

    #[test]
    fn missing_payroll_is_zero_and_visible() {
        let a = assume(None);
        assert!(a.payroll.is_zero());
        let r = rep(Some(start()), &months(2), &a, &Context::default());
        assert!(r.warnings.iter().any(|w| w.contains("Payroll contributions are not counted")));
        assert!(r.assumptions.iter().any(|x| x.id == "payroll-contributions" && x.label.contains("not counted")));
    }

    #[test]
    fn other_parts_stay_out_of_net_worth_with_a_warning() {
        let st = start();
        let with_other = Start { other: d(250_000), ..st.clone() };
        let a = assume(None);
        let r = rep(Some(with_other.clone()), &months(2), &a, &Context::default());
        let base = rep(Some(st.clone()), &months(2), &a, &Context::default());
        assert_eq!(r.months[1].net_worth, base.months[1].net_worth);
        assert_eq!(with_other.net_worth(), st.net_worth());
        assert!(r.warnings.iter().any(|w| w
            == "Not in this forecast: other things you own or owe, worth $250,000 today."));
        assert!(!base.warnings.iter().any(|w| w.starts_with("Not in this forecast")));
    }

    #[test]
    fn the_first_month_counts_only_the_days_left() {
        let first = NaiveDate::from_ymd_opt(2030, 1, 1).unwrap();
        let today = NaiveDate::from_ymd_opt(2030, 1, 22).unwrap();
        assert!((first_fraction(today, first) - 9.0 / 31.0).abs() < 1e-12);
        assert_eq!(first_fraction(today, NaiveDate::from_ymd_opt(2030, 2, 1).unwrap()), 1.0);
        let mut a = assume(None);
        let full = project(&start(), &months(2), &a, None);
        a.first_fraction = 9.0 / 31.0;
        let part = project(&start(), &months(2), &a, None);
        assert!(part[0].growth < full[0].growth);
        assert!(part[0].growth > Decimal::ZERO);
    }

    fn facts(used: i64, last12: i64) -> super::super::spending_check::SpendingFacts {
        super::super::spending_check::SpendingFacts {
            used: d(used),
            source: "your setting".into(),
            decider: super::super::spending_check::Decider::Setting,
            last12: d(last12),
            skipped: d(0),
            typical: d(last12 - 100),
            left_out: vec![("Trips".into(), NaiveDate::from_ymd_opt(2029, 7, 1).unwrap())],
            unusual_months: 1,
            unusual_per_month: d(100),
            pay_per_cheque: d(2000),
            cheques_year: d(26),
            extra_income_year: d(500),
            as_last_year: None,
        }
    }

    #[test]
    fn the_spending_rows_name_their_source_and_the_warning_shows_only_when_far() {
        let day = NaiveDate::from_ymd_opt(2030, 1, 5).unwrap();
        let mut far = assume(None);
        far.add_spending(&facts(2000, 1310), day);
        let ids: Vec<&str> = far.rows.iter().map(|r| r.id.as_str()).collect();
        for id in ["spending-month", "spending-last-12", "spending-typical", "pay-per-cheque", "cheques-year", "extra-income-year"] {
            assert!(ids.contains(&id), "{id}");
        }
        let row = far.rows.iter().find(|r| r.id == "spending-month").unwrap();
        // The range holds both numbers, whichever is higher.
        assert_eq!((row.value, row.low, row.high, row.source.as_str()), (2000.0, 1310.0, 2000.0, "your setting"));
        let mut below = assume(None);
        below.add_spending(&facts(1000, 1310), day);
        let r = below.rows.iter().find(|r| r.id == "spending-month").unwrap();
        assert_eq!((r.value, r.low, r.high), (1000.0, 1000.0, 1310.0));
        let usual = far.rows.iter().find(|r| r.id == "spending-typical").unwrap();
        assert!(usual.label.starts_with("Your usual month, without unusual costs"), "{}", usual.label);
        let unusual = far.rows.iter().find(|r| r.id == "spending-unusual").unwrap();
        assert!(unusual.label.contains("came up in 1 of 12 months"), "{}", unusual.label);
        // Unusual costs in fewer than 4 months give no warning; 4 or more do.
        assert!(!far.warnings.iter().any(|w| w.contains("Unusual costs came up")));
        let mut often = facts(2000, 1310);
        often.unusual_months = 10;
        often.unusual_per_month = d(1200);
        let mut o = assume(None);
        o.add_spending(&often, day);
        assert!(
            o.warnings.contains(&"Unusual costs came up in 10 of 12 months, about $1,200 a month. Plan for them.".to_string()),
            "{:?}",
            o.warnings
        );
        assert!(row.change_where.starts_with("Your cashcast.toml"), "{}", row.change_where);
        assert_eq!(
            far.warnings,
            vec!["The forecast uses $2,000 a month for spending; your last 12 months averaged $1,310."]
        );
        let mut near = assume(None);
        near.add_spending(&facts(1300, 1310), day);
        assert!(near.warnings.is_empty());
        // Every new row says where to change it in words.
        for r in &far.rows {
            assert!(!r.change_where.contains(&r.id), "{}: {}", r.id, r.change_where);
        }
    }

    #[test]
    fn the_scenario_is_shown_only_when_it_was_computed() {
        let a = assume(None);
        let base = rep(Some(start()), &months(3), &a, &Context::default());
        let mut alt_months = months(3);
        alt_months[2].cash_end += d(500);
        let alt = rep(Some(start()), &alt_months, &a, &Context::default());
        let alt_nw = alt.months.last().unwrap().net_worth;
        assert!(alt_nw > base.months.last().unwrap().net_worth);
        let with = base_clone(&base).with_spending(Some(&alt), &facts(2000, 1310));
        assert_eq!(with.if_spending_as_last_year, Some((d(1310), alt_nw)));
        let json = with.to_json();
        assert_eq!(json.get("ifSpendingAsLastYear").map(|j| j.py_str()), Some(alt_nw.to_string()));
        assert!(with.render().contains("If spending matched your last 12 months (1,310.00 a month)"));
        // The unusual costs are in the private output, with their labels and months.
        assert!(with.render().contains("Trips (Jul 2029)"));
        assert!(json.get("spendingLeftOut").is_some());
        // Close to the setting: no scenario, no key, no line.
        let without = base_clone(&base).with_spending(None, &facts(1300, 1310));
        assert!(without.if_spending_as_last_year.is_none());
        assert!(without.to_json().get("ifSpendingAsLastYear").is_none());
        assert!(!without.render().contains("If spending matched"));
    }

    fn base_clone(r: &Report) -> Report {
        Report::new(r.as_of, r.start.clone(), r.months.clone(), r.assumptions.clone(), r.warnings.clone())
    }

    #[test]
    fn a_card_credit_is_said_in_words() {
        let st = Start { debts: Decimal::new(-78507, 2), ..start() };
        let ms = project(&st, &months(1), &assume(None), None);
        assert_eq!(ms[0].debts_note.as_deref(), Some("$785.07 owed to you"));
        let r = rep(Some(st), &months(1), &assume(None), &Context::default());
        assert!(r.render().contains("owed to you"));
        assert!(!r.render().contains("Debts -"));
        let json = crate::core::pyjson::dumps(&r.to_json(), None, false);
        assert!(json.contains("\"debtsNote\": \"$785.07 owed to you\""), "{json}");
    }

    #[test]
    fn changing_text_uses_words_not_ids() {
        let a = assume(None);
        for r in &a.rows {
            assert!(!r.change_where.contains(&r.id), "{}: {}", r.id, r.change_where);
            assert!(!r.change_where.contains("goals.risk"), "{}", r.change_where);
        }
        assert!(a.rows.iter().any(|r| r.change_where.starts_with("Your own facts file")));
    }

    #[test]
    fn the_fee_comes_off_stocks_and_bonds() {
        let a = assume(None);
        assert!((a.equity - (0.065 - 0.0019)).abs() < 1e-12);
        assert!((a.bonds - (0.032 - 0.0019)).abs() < 1e-12);
    }

    #[test]
    fn an_unknown_risk_word_warns_and_a_wild_rate_is_clamped() {
        let a = assumptions(&Json::Obj(vec![]), "wild", None);
        assert!(a.warnings.iter().any(|w| w.contains("Unknown risk level \"wild\"")));
        assert!(monthly(-1.5).is_finite());
        assert!(monthly(-1.0) > -1.0);
    }

    #[test]
    fn the_miss_matrix_is_indexed_by_months_ahead() {
        use super::super::backtest::Miss;
        let o = NaiveDate::from_ymd_opt(2029, 1, 1).unwrap();
        let mk = |ahead, actual: i64| Miss {
            origin: o,
            ahead,
            line: "month_end".into(),
            forecast: Decimal::ZERO,
            actual: Decimal::from(actual),
        };
        // Month 2 ahead is missing: month 3 must stay at index 2.
        let m = miss_matrix(&[mk(3, 30), mk(1, 10)]);
        assert_eq!(m.len(), 1);
        assert_eq!(m[0][0], 10.0);
        assert!(m[0][1].is_nan());
        assert_eq!(m[0][2], 30.0);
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
        let r = rep(Some(start()), &months(2), &assume(None), &Context::default());
        let text = r.render() + &crate::core::pyjson::dumps(&r.to_json(), Some(1), false);
        assert!(!text.contains("CANARY"));
    }

    #[test]
    fn a_monthly_value_warns_only_after_35_days_and_shows_its_date() {
        let start = Some(Start::from_kinds(&BTreeMap::from([(
            "investment".to_string(),
            10.0,
        )])));
        let warnings = |age: i64| {
            let ctx = Context {
                items: vec![ItemView {
                    kind: "investment".into(),
                    label: "CANARY Plan".into(),
                    as_of: Some(day() - chrono::Duration::days(age)),
                    monthly: true,
                    ..ItemView::default()
                }],
                ..Context::default()
            };
            let none = assume(None);
            report(day(), start.clone(), None, &[], &none, None, &[], 1.0, &ctx)
                .warnings
                .join(" ")
        };
        let kept = warnings(35);
        assert!(!kept.contains("Record fresh balances"), "{kept}");
        assert!(
            kept.contains("Downloaded monthly, not read this week: CANARY Plan ("),
            "{kept}"
        );
        assert!(warnings(36).contains("36 days old"));
    }
}
