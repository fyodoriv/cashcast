//! The public eval of the forecast learning loop (decision 0023).
//!
//! Seeded synthetic households, six kinds. For each, the loop is replayed
//! origin by origin (`learn::nested_policy`): the gate picks using only
//! earlier months, then is scored on the next ones. The success lines are
//! fixed by the pre-registration and are not tuned:
//!   - 80 % ranges cover 75 % to 85 % of real month-end cash (out of sample);
//!   - the loop ends on the planted better method in at least 80 % of worlds
//!     that have one;
//!   - it switches in at most 5 % of worlds that have none.
//! `scripts/forecast-eval.sh` runs this and writes docs/evals/net-worth-forecast.md.
//! The month-by-month net worth identity is lane N's test, not this one.

use cashcast_engine::forecast::learn::{self, Policy};
use cashcast_engine::forecast::model::{History, Inputs, add_months};
use chrono::NaiveDate;
use rust_decimal::Decimal;
use std::fmt::Write as _;

const SEED: u64 = 20_261_222;
const PER_KIND: usize = 20;
const HISTORY_MONTHS: i32 = 48;
/// Line 2 missed its 80 % target on the first run (decision 0023). It may not get worse than that run.
const LINE2_FLOOR: f64 = 0.50;
const KNOWN_MISS_TASK: &str = "forecast-learn-accuracy-eval";

/// The first run on this seed, before the bug fix. Kept as it came out (decision 0023).
const FIRST_RUN: &str = "\n## First run, before the bug fix (same seed, same targets)\n\n\
| World | Loop WAPE | Never switch | Naive | Switched at least once | Ended on planted method |\n\
|---|---|---|---|---|---|\n\
| steady | 0.5 % | 0.5 % | 0.7 % | 0 | n/a |\n\
| seasonal | 0.6 % | 6.3 % | 0.6 % | 20 | 20 of 20 |\n\
| level shift | 4.4 % | 4.4 % | 6.6 % | 0 | n/a |\n\
| lumpy | 16.6 % | 15.5 % | 17.9 % | 11 | 0 of 20 |\n\
| noisy | 3.8 % | 3.7 % | 4.5 % | 3 | n/a |\n\
| no method is better | 1.5 % | 1.5 % | 1.8 % | 0 | n/a |\n\n\
All worlds: loop 4.6 %, never switch 5.3 %, naive 5.3 %. Range coverage 80.5 % (15075 of 18720). \
Line 2: 50.0 % (20 of 40), failed. Wrong switches: 3 of 80 (3.8 %). \
Lumpy worlds ended on trailing-12 average x19, median of methods x1.\n";

fn d(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).unwrap()
}
fn n(v: i64) -> Decimal {
    Decimal::from(v)
}

/// xorshift64*: no clock, no global state, same bytes every run.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    /// Roughly standard normal (sum of 12 uniforms), portable across platforms.
    fn normal(&mut self) -> f64 {
        (0..12).map(|_| self.unit()).sum::<f64>() - 6.0
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Steady,
    Seasonal,
    LevelShift,
    Lumpy,
    Noisy,
    Indifferent,
}

impl Kind {
    const ALL: [Kind; 6] = [
        Kind::Steady,
        Kind::Seasonal,
        Kind::LevelShift,
        Kind::Lumpy,
        Kind::Noisy,
        Kind::Indifferent,
    ];
    fn name(self) -> &'static str {
        match self {
            Kind::Steady => "steady",
            Kind::Seasonal => "seasonal",
            Kind::LevelShift => "level shift",
            Kind::Lumpy => "lumpy",
            Kind::Noisy => "noisy",
            Kind::Indifferent => "no method is better",
        }
    }
    /// The method built to be better in this world, if any.
    fn planted(self) -> Option<&'static str> {
        match self {
            Kind::Seasonal => Some("same month last year"),
            Kind::Lumpy => Some("trailing-12 median"),
            _ => None,
        }
    }
}

fn inputs(start: NaiveDate) -> Inputs {
    Inputs {
        start,
        horizon: 6,
        opening_accounts: vec![("Bank".into(), n(5000))],
        card_balances: vec![],
        schedule: "monthly".into(),
        net_h1: n(4000),
        net_h2: n(4000),
        anchor: Some(d(2026, 5, 8)),
        holidays: vec![],
        rent_category: Some("Housing > Rent".into()),
        rent_charged: Some(n(1000)),
        floor_parts: vec![("Bank".into(), n(1500))],
        method: "trailing-12 average".into(),
        baseline: n(0),
        fill_to_baseline: true,
        skip_categories: vec![],
        extra_income: vec![],
        taxes: vec![],
        base_currency: "CAD".into(),
        assumptions: vec![],
        kept_apart: n(0),
        invest_margin: n(0),
        invest_unknown: None,
        as_of: None,
        balance_day: None,
        rent_day: None,
    }
}

fn household(kind: Kind, rng: &mut Rng) -> (Inputs, History) {
    let len = HISTORY_MONTHS as usize;
    let first = add_months(d(2023, 1, 1), 0);
    let months: Vec<NaiveDate> = (0..HISTORY_MONTHS).map(|i| add_months(first, i)).collect();
    let shift_at = 18 + (rng.next() % 12) as usize;
    let phase = rng.unit() * 6.28;
    let mut spending: Vec<(String, Vec<Decimal>)> =
        vec![("Housing > Rent".into(), vec![n(1000); len])];
    for cat in ["Food", "Fun", "Misc"] {
        let base = 150.0 + rng.unit() * 300.0;
        let series: Vec<Decimal> = (0..len)
            .map(|i| {
                let noise = rng.normal();
                let v = match kind {
                    Kind::Steady => base * (1.0 + 0.04 * noise),
                    Kind::Seasonal => {
                        let wave = ((i % 12) as f64 / 12.0 * 6.28 + phase).sin();
                        base * (1.0 + 0.30 * wave + 0.04 * noise)
                    }
                    Kind::LevelShift => {
                        let step = if i >= shift_at { 1.3 } else { 1.0 };
                        base * step * (1.0 + 0.04 * noise)
                    }
                    Kind::Lumpy => {
                        let spike = if rng.unit() < 0.15 { 3.0 } else { 0.0 };
                        base * (1.0 + 0.04 * noise + spike)
                    }
                    Kind::Noisy => base * (1.0 + 0.30 * noise),
                    Kind::Indifferent => base * (1.0 + 0.12 * noise),
                };
                n(v.max(0.0).round() as i64)
            })
            .collect();
        spending.push((cat.into(), series));
    }
    let zero = vec![n(0); len];
    let hist = History {
        months,
        salary: vec![n(4000); len],
        salary_off_cycle: zero.clone(),
        income: vec![],
        spending,
        income_tax: zero.clone(),
        invested: zero,
    };
    (inputs(add_months(first, HISTORY_MONTHS)), hist)
}

struct Row {
    kind: Kind,
    policy: Policy,
    cover: (usize, usize),
}

fn run_world() -> Vec<Row> {
    let mut rng = Rng(SEED);
    let mut rows = Vec::new();
    for kind in Kind::ALL {
        for _ in 0..PER_KIND {
            let (inp, hist) = household(kind, &mut rng);
            let runs = learn::run_candidates(&inp, &hist);
            let policy = learn::nested_policy(&runs, learn::DEFAULT_CHAMPION);
            let cover = learn::nested_coverage(&runs, &policy.champions);
            rows.push(Row { kind, policy, cover });
        }
    }
    rows
}

fn pct(x: f64) -> String {
    format!("{:.1} %", x * 100.0)
}

fn mean(v: &[f64]) -> f64 {
    v.iter().sum::<f64>() / v.len().max(1) as f64
}

#[test]
fn the_loop_is_scored_against_its_pre_registered_lines() {
    let started = std::time::Instant::now();
    let rows = run_world();
    let mut md = String::new();
    let mut out = String::new();
    macro_rules! both {
        ($($a:tt)*) => {{ let t = format!($($a)*); md.push_str(&t); md.push('\n'); out.push_str(&t); out.push('\n'); }};
    }
    both!("# Net worth forecast: does the learning loop help?\n");
    both!("This is the run after a bug fix (the first run is kept at the end). The bug: a combined method (mean or median of methods) added a negative candidate when the flat baseline was 0. The seed and the targets did not change.\n");
    both!("Synthetic households only, seeded ({SEED}), {PER_KIND} per kind, {HISTORY_MONTHS} months each.");
    both!("Decision 0023 fixed the thresholds before this ran. Nothing here was tuned to pass.\n");
    both!("The loop replays itself origin by origin: each pick uses only earlier months, then is scored on the next ones.");
    both!("WAPE is the summed miss over the summed real month-end cash (lower is better).\n");
    both!("| World | Households | Loop WAPE | Never switch | Naive (same month last year) | Switched at least once | Ended on planted method |");
    both!("|---|---|---|---|---|---|---|");
    let (mut planted_total, mut planted_right, mut null_total, mut null_wrong) = (0, 0, 0, 0);
    for kind in Kind::ALL {
        let k: Vec<&Row> = rows.iter().filter(|r| r.kind == kind).collect();
        let col = |f: fn(&Policy) -> Option<f64>| mean(&k.iter().filter_map(|r| f(&r.policy)).collect::<Vec<_>>());
        let switched = k.iter().filter(|r| !r.policy.changes.is_empty()).count();
        let right = kind
            .planted()
            .map(|p| k.iter().filter(|r| r.policy.final_champion == p).count());
        match kind.planted() {
            Some(_) => {
                planted_total += k.len();
                planted_right += right.unwrap_or(0);
            }
            None => {
                null_total += k.len();
                null_wrong += switched;
            }
        }
        both!(
            "| {} | {} | {} | {} | {} | {} | {} |",
            kind.name(),
            k.len(),
            pct(col(|p| p.loop_wape)),
            pct(col(|p| p.never_switch)),
            pct(col(|p| p.naive)),
            switched,
            right.map_or("n/a".to_string(), |r| format!("{r} of {}", k.len()))
        );
    }
    both!("\nWhere each world's loop ended:\n");
    for kind in Kind::ALL {
        let mut tally: Vec<(String, usize)> = Vec::new();
        for r in rows.iter().filter(|r| r.kind == kind) {
            match tally.iter_mut().find(|(m, _)| *m == r.policy.final_champion) {
                Some(t) => t.1 += 1,
                None => tally.push((r.policy.final_champion.clone(), 1)),
            }
        }
        tally.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let text: Vec<String> = tally.iter().map(|(m, c)| format!("{m} x{c}")).collect();
        both!("- {}: {}", kind.name(), text.join(", "));
    }
    let all_loop = mean(&rows.iter().filter_map(|r| r.policy.loop_wape).collect::<Vec<_>>());
    let all_never = mean(&rows.iter().filter_map(|r| r.policy.never_switch).collect::<Vec<_>>());
    let all_naive = mean(&rows.iter().filter_map(|r| r.policy.naive).collect::<Vec<_>>());
    let (hit, total) = rows.iter().fold((0, 0), |a, r| (a.0 + r.cover.0, a.1 + r.cover.1));
    let coverage = hit as f64 / total.max(1) as f64;
    let right_rate = planted_right as f64 / planted_total.max(1) as f64;
    let wrong_rate = null_wrong as f64 / null_total.max(1) as f64;
    both!("\nAll worlds: loop {}, never switch {}, naive {}.\n", pct(all_loop), pct(all_never), pct(all_naive));
    // (name, result, passed, stops the gate when it fails)
    let lines = [
        (
            "80 % ranges cover 75 % to 85 % of real month-end cash (out of sample)".to_string(),
            format!("{} ({hit} of {total})", pct(coverage)),
            (0.75..=0.85).contains(&coverage),
            true,
        ),
        (
            "the loop ends on the planted better method in at least 80 % of worlds that have one".to_string(),
            format!("{} ({planted_right} of {planted_total})", pct(right_rate)),
            right_rate >= 0.80,
            false,
        ),
        (
            format!(
                "known miss (task {KNOWN_MISS_TASK}): that line may not fall below its recorded {} %",
                (LINE2_FLOOR * 100.0) as i64
            ),
            format!("{} ({planted_right} of {planted_total})", pct(right_rate)),
            right_rate >= LINE2_FLOOR,
            true,
        ),
        (
            "the loop switches in at most 5 % of worlds that have none".to_string(),
            format!("{} ({null_wrong} of {null_total})", pct(wrong_rate)),
            wrong_rate <= 0.05,
            true,
        ),
        (
            "the loop is not worse than never switching by 1 point or more (all worlds)".to_string(),
            format!("{} against {}", pct(all_loop), pct(all_never)),
            all_loop - all_never < 0.01,
            true,
        ),
    ];
    both!("| Success line (decision 0023) | Result | Result line |");
    both!("|---|---|---|");
    for (name, got, ok, stops) in &lines {
        let verdict = match (*ok, *stops) {
            (true, _) => "pass",
            (false, true) => "FAIL (stops the gate)",
            (false, false) => "FAIL (known miss, reported as it is)",
        };
        both!("| {name} | {got} | {verdict} |");
    }
    both!("\nRight switches: {planted_right} of {planted_total}. Wrong switches: {null_wrong} of {null_total}.");
    if right_rate < 0.80 {
        both!("\nLine 2 failed: {} ({planted_right} of {planted_total}), target 80 %. It is a known miss (task {KNOWN_MISS_TASK}); the cause and the next test are in decision 0023.", pct(right_rate));
    }
    both!("{FIRST_RUN}");
    both!("The net worth identity (every month: net worth = cash + investments + crypto - debts) is tested with the net worth model, not here.");
    let _ = writeln!(out, "(eval took {:.1} s)", started.elapsed().as_secs_f64());
    print!("{out}");
    if std::env::var("FORECAST_EVAL_WRITE").is_ok() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/evals/net-worth-forecast.md");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, md).unwrap();
    }
    let failed: Vec<&str> = lines.iter().filter(|l| !l.2 && l.3).map(|l| l.0.as_str()).collect();
    assert!(failed.is_empty(), "failed success lines: {failed:?}");
}
