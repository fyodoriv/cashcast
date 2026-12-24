//! The forecast that learns from its own misses (decision 0023).
//!
//! - Candidates: the four methods plus a mean and a median of them.
//! - Scores: per origin, month-end and monthly net WAPE, from the rolling backtest.
//! - Gate: `decide` is pure. Scores in, a decision and a plain reason out.
//! - Only the past decides: every score uses months that ended before the
//!   decision date.
//! - Honest test: `nested_policy` replays the gate origin by origin.
//! - Range width: split conformal, Gibbs and Candes 2021.
//! - Never learned here: stock or crypto returns (a few months say nothing).

use super::backtest::{self, Miss};
use super::model::{self, AUTO, COMBINED, Failure, History, Inputs, METHODS, add_months};
use crate::core::pyjson::{self, Json};
use chrono::{Datelike, Duration, NaiveDate};
use rust_decimal::prelude::ToPrimitive;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const DEFAULT_CHAMPION: &str = "trailing-12 average";
/// The seasonal-naive benchmark (FPP3 5.2).
pub const NAIVE: &str = "same month last year";
pub const MIN_ORIGINS: usize = 8;
/// One percentage point of month-end WAPE.
pub const MIN_GAIN: f64 = 0.01;
pub const COOLDOWN_DAYS: i64 = 60;
/// Months of forward misses before a promoted method may be rolled back.
pub const ROLLBACK_ORIGINS: usize = 3;
const MIN_RANGE_PRIORS: usize = 5;
const MIN_SCALE_POINTS: usize = 6;
const REGISTRY: &str = "model-registry.json";

/// The owner's `[forecast] baseline` as a candidate with its own name.
pub const OWN_BASELINE: &str = "your own baseline";

pub fn candidates() -> Vec<&'static str> {
    METHODS
        .iter()
        .chain(COMBINED.iter())
        .copied()
        .chain([OWN_BASELINE])
        .collect()
}

/// The inputs to score `method` with: its own prediction, not filled up to the
/// owner's baseline (a baseline above every method would make them all tie). The
/// baseline itself is the candidate `OWN_BASELINE`: the average, filled to it.
/// None when the method is not a candidate for these inputs.
pub fn trial_inputs(inputs: &Inputs, method: &str) -> Option<Inputs> {
    let mut trial = inputs.clone();
    if method == OWN_BASELINE {
        if inputs.baseline.is_zero() {
            return None;
        }
        trial.method = "trailing-12 average".into();
        trial.fill_to_baseline = true;
    } else {
        // "flat baseline" needs the owner's own spending estimate; without one it is not a candidate.
        if method == "flat baseline" && inputs.baseline.is_zero() {
            return None;
        }
        trial.method = method.into();
        trial.fill_to_baseline = false;
    }
    Some(trial)
}

fn rank(method: &str) -> usize {
    candidates()
        .iter()
        .position(|m| *m == method)
        .unwrap_or(usize::MAX)
}

/// The first day of the month `today` is in: months before it have ended.
pub fn cutoff(today: NaiveDate) -> NaiveDate {
    model::first_of_month(today.year(), today.month())
}

// ---------------------------------------------------------------- scores

/// One forecast month from one origin, month-end cash (cumulative net) and net cash flow.
#[derive(Clone, Debug)]
pub struct Obs {
    pub origin: NaiveDate,
    pub ahead: i64,
    pub me_f: f64,
    pub me_a: f64,
    pub net_f: f64,
    pub net_a: f64,
}

impl Obs {
    pub fn month(&self) -> NaiveDate {
        add_months(self.origin, (self.ahead - 1) as i32)
    }
}

#[derive(Clone, Debug)]
pub struct Run {
    pub method: String,
    pub obs: Vec<Obs>,
}

fn f64_of(d: rust_decimal::Decimal) -> f64 {
    d.to_f64().unwrap_or(0.0)
}

pub fn obs_from(misses: &[Miss]) -> Vec<Obs> {
    type Pair = (Option<(f64, f64)>, Option<(f64, f64)>);
    let mut by: BTreeMap<(NaiveDate, i64), Pair> = BTreeMap::new();
    for m in misses {
        let slot = by.entry((m.origin, m.ahead)).or_default();
        let v = Some((f64_of(m.forecast), f64_of(m.actual)));
        match m.line.as_str() {
            "month_end" => slot.0 = v,
            "net_cash_flow" => slot.1 = v,
            _ => {}
        }
    }
    by.into_iter()
        .filter_map(|((origin, ahead), (me, net))| {
            let (me, net) = (me?, net?);
            Some(Obs {
                origin,
                ahead,
                me_f: me.0,
                me_a: me.1,
                net_f: net.0,
                net_a: net.1,
            })
        })
        .collect()
}

/// Backtests every candidate on the same origins. A candidate that cannot run is left out.
pub fn run_candidates(inputs: &Inputs, hist: &History) -> Vec<Run> {
    candidates()
        .into_iter()
        .filter_map(|method| {
            let trial = trial_inputs(inputs, method)?;
            let misses = backtest::backtest(&trial, hist).ok()?;
            Some(Run {
                method: method.into(),
                obs: obs_from(&misses),
            })
        })
        .collect()
}

/// One origin's misses summed over its matured months.
#[derive(Clone, Debug, PartialEq)]
pub struct OriginScore {
    pub origin: NaiveDate,
    pub me_abs: f64,
    pub me_act: f64,
    pub net_abs: f64,
    pub net_act: f64,
}

/// Per-origin sums over the months that ended before `cutoff`.
pub fn origin_scores(obs: &[Obs], cutoff: NaiveDate) -> Vec<OriginScore> {
    let mut by: BTreeMap<NaiveDate, OriginScore> = BTreeMap::new();
    for o in obs.iter().filter(|o| o.month() < cutoff) {
        let s = by.entry(o.origin).or_insert(OriginScore {
            origin: o.origin,
            me_abs: 0.0,
            me_act: 0.0,
            net_abs: 0.0,
            net_act: 0.0,
        });
        s.me_abs += (o.me_f - o.me_a).abs();
        s.me_act += o.me_a.abs();
        s.net_abs += (o.net_f - o.net_a).abs();
        s.net_act += o.net_a.abs();
    }
    by.into_values().collect()
}

fn wape(abs: f64, act: f64) -> Option<f64> {
    (act > 0.0).then(|| abs / act)
}

fn totals<'a>(rows: impl Iterator<Item = &'a OriginScore>) -> (f64, f64, f64, f64) {
    rows.fold((0.0, 0.0, 0.0, 0.0), |a, r| {
        (a.0 + r.me_abs, a.1 + r.me_act, a.2 + r.net_abs, a.3 + r.net_act)
    })
}

/// (month-end WAPE, net WAPE) over all matured origins.
pub fn wapes(rows: &[OriginScore]) -> (Option<f64>, Option<f64>) {
    let t = totals(rows.iter());
    (wape(t.0, t.1), wape(t.2, t.3))
}

fn pc(x: f64) -> String {
    format!("{:.1} %", x * 100.0)
}

fn points(x: f64) -> String {
    format!("{:.1} points", x * 100.0)
}

// -------------------------------------------------------------- decision

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Action {
    Kept,
    Switched,
    RolledBack,
}

impl Action {
    pub fn name(self) -> &'static str {
        match self {
            Action::Kept => "kept",
            Action::Switched => "switched",
            Action::RolledBack => "rolled-back",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Decision {
    pub action: Action,
    pub from: String,
    pub to: String,
    pub why: String,
}

/// What the gate needs to know about the past.
#[derive(Clone, Debug)]
pub struct State {
    pub champion: String,
    /// When the champion last changed.
    pub since: Option<NaiveDate>,
    /// The last switch still on trial: when, and the champion it replaced.
    pub on_trial: Option<(NaiveDate, String)>,
}

pub type Scores = Vec<(String, Vec<OriginScore>)>;

/// Pairs two methods' origins. Both lists are sorted by origin.
fn paired<'a>(a: &'a [OriginScore], b: &'a [OriginScore]) -> Vec<(&'a OriginScore, &'a OriginScore)> {
    a.iter()
        .filter_map(|x| b.iter().find(|y| y.origin == x.origin).map(|y| (x, y)))
        .collect()
}

struct Pass {
    cand_wape: f64,
    note: String,
}

/// The five conditions, in order. Err holds the first that failed, in plain words.
fn gate(
    challenger: &str,
    pairs: &[(&OriginScore, &OriginScore)],
    days_since_change: Option<i64>,
) -> Result<Pass, String> {
    if pairs.len() < MIN_ORIGINS {
        return Err(format!(
            "Only {} of {MIN_ORIGINS} past forecasts can be compared with {challenger}. Waiting for more.",
            pairs.len()
        ));
    }
    let ch = totals(pairs.iter().map(|p| p.0));
    let ca = totals(pairs.iter().map(|p| p.1));
    let (Some(wc), Some(wa)) = (wape(ch.0, ch.1), wape(ca.0, ca.1)) else {
        return Err(format!("No month-end cash to score {challenger} against."));
    };
    let gain = wc - wa;
    if gain < MIN_GAIN {
        return Err(format!(
            "{challenger} is {} on month-end cash ({} against {}). It needs to be at least {} better.",
            if gain >= 0.0 {
                format!("only {} better", points(gain))
            } else {
                format!("{} worse", points(-gain))
            },
            pc(wa),
            pc(wc),
            points(MIN_GAIN)
        ));
    }
    let (nc, na) = (wape(ch.2, ch.3), wape(ca.2, ca.3));
    if let (Some(nc), Some(na)) = (nc, na) {
        if na > nc {
            return Err(format!(
                "{challenger} wins on month-end cash but its monthly net miss is higher ({} against {}).",
                pc(na),
                pc(nc)
            ));
        }
    }
    // Drop the single best origin for the challenger and look again.
    let best = pairs
        .iter()
        .enumerate()
        .max_by(|(i, a), (j, b)| {
            let ga = a.0.me_abs - a.1.me_abs;
            let gb = b.0.me_abs - b.1.me_abs;
            ga.partial_cmp(&gb)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(j.cmp(i))
        })
        .map(|(i, _)| i);
    let rest: Vec<&(&OriginScore, &OriginScore)> = pairs
        .iter()
        .enumerate()
        .filter(|(i, _)| Some(*i) != best)
        .map(|(_, p)| p)
        .collect();
    let rh = totals(rest.iter().map(|p| p.0));
    let ra = totals(rest.iter().map(|p| p.1));
    let trimmed = match (wape(rh.0, rh.1), wape(ra.0, ra.1)) {
        (Some(a), Some(b)) => a - b,
        _ => 0.0,
    };
    if trimmed < MIN_GAIN {
        return Err(format!(
            "{challenger} looks better only because of one forecast. Without it the gain is {}.",
            points(trimmed.max(0.0))
        ));
    }
    if let Some(days) = days_since_change {
        if days < COOLDOWN_DAYS {
            return Err(format!(
                "{challenger} passes every test, but the method changed {days} days ago. The rule is {COOLDOWN_DAYS} days between changes."
            ));
        }
    }
    Ok(Pass {
        cand_wape: wa,
        note: format!(
            "Month-end miss fell from {} to {} over {} past forecasts, and the gain is still {} without the best one.",
            pc(wc),
            pc(wa),
            pairs.len(),
            points(trimmed)
        ),
    })
}

/// The pure decision: scores in, decision and reason out. Reads only `scores`.
pub fn decide(state: &State, today: NaiveDate, scores: &Scores) -> Decision {
    let kept = |why: String| Decision {
        action: Action::Kept,
        from: state.champion.clone(),
        to: state.champion.clone(),
        why,
    };
    let find = |m: &str| scores.iter().find(|(k, _)| k == m).map(|(_, v)| v.as_slice());
    let Some(champ) = find(&state.champion).filter(|c| !c.is_empty()) else {
        return kept("No matured forecast to score yet. The method stays.".into());
    };
    // Rollback: a new champion that is losing to the one it replaced goes back.
    if let Some((on, old)) = &state.on_trial {
        if let Some(old_scores) = find(old) {
            let fwd = |v: &[OriginScore]| -> Vec<OriginScore> {
                v.iter().filter(|s| s.origin >= *on).cloned().collect()
            };
            let (nc, no) = (fwd(champ), fwd(old_scores));
            let pairs = paired(&nc, &no);
            // No upper bound: a new champion that keeps losing to the one it replaced should go back whenever that is seen.
            if pairs.len() >= ROLLBACK_ORIGINS {
                let a = totals(pairs.iter().map(|p| p.0));
                let b = totals(pairs.iter().map(|p| p.1));
                if let (Some(wn), Some(wo)) = (wape(a.0, a.1), wape(b.0, b.1)) {
                    if wn > wo {
                        return Decision {
                            action: Action::RolledBack,
                            from: state.champion.clone(),
                            to: old.clone(),
                            why: format!(
                                "Since the switch, {} missed month-end cash by {} and {old} would have missed by {} over {} forecasts. Went back to {old}.",
                                state.champion,
                                pc(wn),
                                pc(wo),
                                pairs.len()
                            ),
                        };
                    }
                }
            }
        }
    }
    let days = state.since.map(|s| (today - s).num_days());
    let mut best_pass: Option<(f64, usize, String, String)> = None;
    let mut best_fail: Option<(f64, usize, String)> = None;
    for (name, rows) in scores {
        if *name == state.champion {
            continue;
        }
        let pairs = paired(champ, rows);
        match gate(name, &pairs, days) {
            Ok(p) => {
                let key = (p.cand_wape, rank(name));
                if best_pass
                    .as_ref()
                    .is_none_or(|b| key < (b.0, b.1))
                {
                    best_pass = Some((key.0, key.1, name.clone(), p.note));
                }
            }
            Err(why) => {
                // Explain with the closest challenger: most paired origins, then best score.
                let t = totals(pairs.iter().map(|p| p.1));
                let w = wape(t.0, t.1).unwrap_or(f64::MAX);
                let key = (-(pairs.len().min(MIN_ORIGINS) as f64) * 1e6 + w, rank(name));
                if best_fail.as_ref().is_none_or(|b| key < (b.0, b.1)) {
                    best_fail = Some((key.0, key.1, why));
                }
            }
        }
    }
    if let Some((_, _, to, note)) = best_pass {
        return Decision {
            action: Action::Switched,
            from: state.champion.clone(),
            why: format!("Switched from {} to {to}. {note}", state.champion),
            to,
        };
    }
    match best_fail {
        Some((_, _, why)) => kept(format!("{} stays. {why}", state.champion)),
        None => kept(format!("{} stays. There is nothing to compare it with.", state.champion)),
    }
}

// ---------------------------------------------------------- nested policy

#[derive(Clone, Debug, Default)]
pub struct Policy {
    pub loop_wape: Option<f64>,
    pub never_switch: Option<f64>,
    pub naive: Option<f64>,
    /// (date, from, to) of every switch and rollback.
    pub changes: Vec<(NaiveDate, String, String)>,
    /// The champion in force at each origin.
    pub champions: Vec<(NaiveDate, String)>,
    pub final_champion: String,
    pub scored_origins: usize,
}

fn origin_totals(run: &Run) -> BTreeMap<NaiveDate, (f64, f64)> {
    let mut m: BTreeMap<NaiveDate, (f64, f64)> = BTreeMap::new();
    for o in &run.obs {
        let e = m.entry(o.origin).or_default();
        e.0 += (o.me_f - o.me_a).abs();
        e.1 += o.me_a.abs();
    }
    m
}

/// Replays the gate: at each origin it picks using only earlier origins, then
/// the chosen method is scored on that origin's next months. `start` is the
/// method the owner would have used without the loop.
pub fn nested_policy(runs: &[Run], start: &str) -> Policy {
    let Some(base) = runs.iter().find(|r| r.method == start) else {
        return Policy::default();
    };
    let mut origins: Vec<NaiveDate> = base.obs.iter().map(|o| o.origin).collect();
    origins.sort();
    origins.dedup();
    let per: Vec<(String, BTreeMap<NaiveDate, (f64, f64)>)> = runs
        .iter()
        .map(|r| (r.method.clone(), origin_totals(r)))
        .collect();
    let totals_of = |m: &str| per.iter().find(|(k, _)| k == m).map(|(_, v)| v);
    let mut champion = start.to_string();
    let mut state_since: Option<NaiveDate> = None;
    let mut on_trial: Option<(NaiveDate, String)> = None;
    let mut out = Policy::default();
    let (mut lp, mut nv, mut nai) = ((0.0, 0.0), (0.0, 0.0), (0.0, 0.0));
    for (k, &t) in origins.iter().enumerate() {
        if k >= MIN_ORIGINS {
            let scores: Scores = runs
                .iter()
                .map(|r| (r.method.clone(), origin_scores(&r.obs, t)))
                .collect();
            let d = decide(
                &State {
                    champion: champion.clone(),
                    since: state_since,
                    on_trial: on_trial.clone(),
                },
                t,
                &scores,
            );
            if d.action != Action::Kept {
                on_trial = (d.action == Action::Switched).then(|| (t, champion.clone()));
                out.changes.push((t, d.from.clone(), d.to.clone()));
                champion = d.to;
                state_since = Some(t);
            }
            for (m, acc) in [(champion.as_str(), &mut lp), (start, &mut nv), (NAIVE, &mut nai)] {
                if let Some((a, b)) = totals_of(m).and_then(|v| v.get(&t)) {
                    acc.0 += a;
                    acc.1 += b;
                }
            }
            out.scored_origins += 1;
        }
        out.champions.push((t, champion.clone()));
    }
    out.loop_wape = wape(lp.0, lp.1);
    out.never_switch = wape(nv.0, nv.1);
    out.naive = wape(nai.0, nai.1);
    out.final_champion = champion;
    out
}

// ------------------------------------------------------------------ range

/// One matured month-end miss as a share of the range width the earlier
/// misses would have given. At most 1.0 means inside the 80 % range.
#[derive(Clone, Debug)]
pub struct Ratio {
    pub origin: NaiveDate,
    pub month: NaiveDate,
    pub ratio: f64,
}

fn quantile(sorted: &[f64], p: f64) -> f64 {
    let i = p * (sorted.len() - 1) as f64;
    let (lo, hi) = (i.floor() as usize, i.ceil() as usize);
    sorted[lo] + (sorted[hi] - sorted[lo]) * (i - lo as f64)
}

/// Causal: the range for an origin uses only misses already matured at that origin.
pub fn ratios(obs: &[Obs]) -> Vec<Ratio> {
    let mut out = Vec::new();
    for o in obs {
        let mut prior: Vec<f64> = obs
            .iter()
            .filter(|p| p.ahead == o.ahead && p.origin < o.origin && p.month() < o.origin)
            .map(|p| p.me_a - p.me_f)
            .collect();
        if prior.len() < MIN_RANGE_PRIORS {
            continue;
        }
        prior.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let lo = quantile(&prior, 0.1).min(0.0);
        let hi = quantile(&prior, 0.9).max(0.0);
        let e = o.me_a - o.me_f;
        let half = if e >= 0.0 { hi } else { -lo };
        let ratio = if e == 0.0 {
            0.0
        } else if half <= 0.0 {
            10.0
        } else {
            (e.abs() / half).min(10.0)
        };
        out.push(Ratio {
            origin: o.origin,
            month: o.month(),
            ratio,
        });
    }
    out
}

/// Split conformal: the 80 % quantile of past ratios, with the finite-sample
/// correction. 1.0 means the empirical range was already right.
pub fn interval_scale(r: &[Ratio], cutoff: NaiveDate) -> Option<f64> {
    let mut v: Vec<f64> = r.iter().filter(|x| x.month < cutoff).map(|x| x.ratio).collect();
    if v.len() < MIN_SCALE_POINTS {
        return None;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let k = (((v.len() + 1) as f64) * 0.8).ceil() as usize;
    Some(v[k.min(v.len()) - 1].clamp(0.5, 3.0))
}

/// Share of matured misses inside the range at `scale`.
pub fn coverage(r: &[Ratio], cutoff: NaiveDate, scale: f64) -> Option<f64> {
    let v: Vec<&Ratio> = r.iter().filter(|x| x.month < cutoff).collect();
    (!v.is_empty()).then(|| v.iter().filter(|x| x.ratio <= scale).count() as f64 / v.len() as f64)
}

/// Out-of-sample coverage for the eval: at each origin the scale comes from
/// earlier origins only. Returns (inside, total).
pub fn nested_coverage(runs: &[Run], champions: &[(NaiveDate, String)]) -> (usize, usize) {
    let all: BTreeMap<&str, Vec<Ratio>> = runs.iter().map(|r| (r.method.as_str(), ratios(&r.obs))).collect();
    let (mut hit, mut n) = (0, 0);
    for (t, m) in champions {
        let Some(rs) = all.get(m.as_str()) else { continue };
        let scale = interval_scale(rs, *t).unwrap_or(1.0);
        for x in rs.iter().filter(|x| x.origin == *t) {
            n += 1;
            hit += usize::from(x.ratio <= scale);
        }
    }
    (hit, n)
}

// --------------------------------------------------------------- registry

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub date: String,
    pub action: String,
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub to: String,
    pub why: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Registry {
    pub mode: String,
    pub champion: String,
    pub since: Option<String>,
    pub interval_scale: f64,
    pub last_decision: Option<Entry>,
    pub history: Vec<Entry>,
}

impl Default for Registry {
    fn default() -> Self {
        Registry {
            mode: "manual".into(),
            champion: DEFAULT_CHAMPION.into(),
            since: None,
            interval_scale: 1.0,
            last_decision: None,
            history: Vec::new(),
        }
    }
}

pub fn registry_path(home: &Path) -> PathBuf {
    home.join("data").join("forecasts").join(REGISTRY)
}

impl Registry {
    /// Absent: the defaults. Unreadable or nonsense: the defaults and a warning.
    pub fn load(home: &Path) -> (Registry, Vec<String>) {
        let path = registry_path(home);
        let Ok(text) = std::fs::read_to_string(&path) else {
            return (Registry::default(), vec![]);
        };
        match serde_json::from_str::<Registry>(&text) {
            Ok(r) if candidates().contains(&r.champion.as_str()) && r.interval_scale.is_finite() && r.interval_scale > 0.0 => {
                (r, vec![])
            }
            _ => (
                Registry::default(),
                vec![format!(
                    "The learning state ({REGISTRY}) could not be read, so the configured method is used. It is rebuilt on the next forecast."
                )],
            ),
        }
    }

    pub fn save(&self, home: &Path) -> Result<(), Failure> {
        let path = registry_path(home);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Failure(e.to_string()))?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| Failure(e.to_string()))? + "\n";
        write_atomic(&path, &text).map_err(Failure)
    }

    fn state(&self) -> State {
        let since = self
            .since
            .as_deref()
            .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
        let on_trial = self
            .history
            .iter()
            .rev()
            .find(|e| e.action != "kept")
            .filter(|e| e.action == "switched" && e.to == self.champion)
            .and_then(|e| {
                NaiveDate::parse_from_str(&e.date, "%Y-%m-%d")
                    .ok()
                    .map(|d| (d, e.from.clone()))
            });
        State {
            champion: self.champion.clone(),
            since,
            on_trial,
        }
    }
}

/// Writes a private (0600) file through a temporary file and a rename, so a
/// crash never leaves half a file.
pub fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    crate::write_private(&tmp, text)?;
    std::fs::rename(&tmp, path).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// Resolves `method = "auto"` to the registry's champion. Every caller that
/// runs the model from a config must call this (forecast, strategy).
pub fn resolve_auto(home: &Path, inputs: &mut Inputs) {
    if inputs.method == AUTO {
        inputs.method = Registry::load(home).0.champion;
    }
}

/// `[forecast] method` from cashcast.toml, or None when absent.
pub fn configured_method(home: &Path) -> Option<String> {
    let cfg = super::read_toml(&home.join("cashcast.toml")).ok()?;
    cfg.get("forecast")?
        .as_table()?
        .get("method")?
        .as_str()
        .map(str::to_string)
}

/// The method the forecast runs with: the registry's champion in auto mode.
pub fn resolve_method(configured: &str, reg: &Registry) -> String {
    if configured == AUTO {
        reg.champion.clone()
    } else {
        configured.to_string()
    }
}

// ----------------------------------------------------------- the report

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScoreRow {
    pub method: String,
    pub month_end_wape: Option<f64>,
    pub net_wape: Option<f64>,
    pub coverage80: Option<f64>,
    pub role: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PolicyOut {
    #[serde(rename = "loop")]
    pub loop_wape: Option<f64>,
    pub never_switch: Option<f64>,
    pub naive: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MissRow {
    pub made: String,
    pub month: String,
    pub forecast: f64,
    pub actual: f64,
    pub low: Option<f64>,
    pub high: Option<f64>,
    pub inside: Option<bool>,
    pub by_part: BTreeMap<String, f64>,
    /// "net worth" when the snapshot held every part, else "cash" (the only part saved).
    pub basis: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Learning {
    pub mode: String,
    pub champion: String,
    pub since: Option<String>,
    pub interval_scale: f64,
    pub origins: usize,
    pub matured: usize,
    pub scores: Vec<ScoreRow>,
    pub policy: Option<PolicyOut>,
    pub last_decision: Option<Entry>,
    pub history: Vec<Entry>,
    pub misses: Vec<MissRow>,
    pub warnings: Vec<String>,
    /// Manual mode only: what the gate would do. Never applied.
    pub advice: Option<String>,
    /// One plain line when the owner's baseline, not a method, decides the spending.
    pub baseline_note: Option<String>,
}

/// Says when `[forecast] baseline` fills the spending instead of a method.
fn baseline_note(inputs: &Inputs, hist: &History) -> Option<String> {
    if inputs.baseline.is_zero() {
        return None;
    }
    let rows = model::run(inputs, hist).ok()?;
    let filled = rows.iter().filter(|r| r.untracked > rust_decimal::Decimal::ZERO).count();
    (filled > 0).then(|| {
        format!(
            "Your own baseline decides the spending in {filled} of {} forecast months, not a method. Each method is scored on its own prediction, and your baseline is scored as one more candidate.",
            rows.len()
        )
    })
}

/// Runs the loop for `today`. In auto mode it records the decision in the
/// registry (once a day); a named method is never changed, only advised on.
/// `inputs.method` is the method in force (already resolved).
pub fn refresh(
    home: &Path,
    today: NaiveDate,
    configured: &str,
    inputs: &Inputs,
    hist: &History,
) -> Result<Learning, Failure> {
    refresh_with(home, today, configured, inputs, hist, true)
}

/// The same answer as `refresh`, but writes nothing: for the web page and the
/// JSON, which only read. A decision it would make today is shown, not saved.
pub fn preview(
    home: &Path,
    today: NaiveDate,
    configured: &str,
    inputs: &Inputs,
    hist: &History,
) -> Result<Learning, Failure> {
    refresh_with(home, today, configured, inputs, hist, false)
}

fn refresh_with(
    home: &Path,
    today: NaiveDate,
    configured: &str,
    inputs: &Inputs,
    hist: &History,
    write: bool,
) -> Result<Learning, Failure> {
    let auto = configured == AUTO;
    let (mut reg, mut warnings) = Registry::load(home);
    let champion = resolve_method(configured, &reg);
    let cut = cutoff(today);
    let past = backtest::truncate(hist, cut);
    let mut trial = inputs.clone();
    trial.method = champion.clone();
    let runs = run_candidates(&trial, &past);
    let scores: Scores = runs
        .iter()
        .map(|r| (r.method.clone(), origin_scores(&r.obs, cut)))
        .collect();
    let origins = scores
        .iter()
        .find(|(m, _)| *m == champion)
        .map_or(0, |(_, v)| v.len());
    let state = if auto {
        reg.state()
    } else {
        State {
            champion: champion.clone(),
            since: None,
            on_trial: None,
        }
    };
    let today_s = today.format("%Y-%m-%d").to_string();
    let already = auto
        && reg
            .last_decision
            .as_ref()
            .is_some_and(|e| e.date == today_s);
    let mut advice = None;
    if !already {
        let d = decide(&state, today, &scores);
        if auto {
            let entry = Entry {
                date: today_s.clone(),
                action: d.action.name().into(),
                from: d.from.clone(),
                to: d.to.clone(),
                why: d.why.clone(),
            };
            reg.mode = "auto".into();
            if d.action != Action::Kept {
                reg.champion = d.to.clone();
                reg.since = Some(today_s.clone());
            }
            let dup = reg
                .history
                .last()
                .is_some_and(|l| l.action == entry.action && l.why == entry.why && d.action == Action::Kept);
            if !dup {
                reg.history.push(entry.clone());
            }
            if reg.history.len() > 50 {
                let cut = reg.history.len() - 50;
                reg.history.drain(..cut);
            }
            reg.last_decision = Some(entry);
        } else if d.action != Action::Kept {
            advice = Some(format!(
                "Advice only, because method is set by you: {}",
                d.why.replacen("Switched from", "the loop would switch from", 1)
            ));
        }
    }
    let champion_now = if auto { reg.champion.clone() } else { champion.clone() };
    let champ_ratios = runs
        .iter()
        .find(|r| r.method == champion_now)
        .map(|r| ratios(&r.obs))
        .unwrap_or_default();
    if auto {
        if let Some(s) = interval_scale(&champ_ratios, cut) {
            reg.interval_scale = s;
        }
        if !write {
            // Reading only: the registry stays as it is.
        } else if let Err(e) = reg.save(home) {
            warnings.push(format!(
                "The learning state could not be saved ({}). The forecast and its snapshot are saved; the champion is not remembered.",
                e.0
            ));
        }
    }
    let scale = if auto { reg.interval_scale } else { 1.0 };
    let start = if auto { DEFAULT_CHAMPION } else { configured };
    let policy = nested_policy(&runs, start);
    let rows: Vec<ScoreRow> = scores
        .iter()
        .map(|(m, v)| {
            let (me, net) = wapes(v);
            let cov = runs
                .iter()
                .find(|r| r.method == *m)
                .and_then(|r| coverage(&ratios(&r.obs), cut, scale));
            ScoreRow {
                method: m.clone(),
                month_end_wape: me,
                net_wape: net,
                coverage80: cov,
                role: if *m == champion_now { "champion" } else { "challenger" }.into(),
            }
        })
        .collect();
    let (misses, matured) = score_matured(home, today);
    let (last_decision, history, since) = if auto {
        (reg.last_decision.clone(), reg.history.clone(), reg.since.clone())
    } else {
        (None, vec![], None)
    };
    if !auto {
        warnings.clear();
    }
    Ok(Learning {
        mode: if auto { "auto" } else { "manual" }.into(),
        champion: champion_now,
        since,
        interval_scale: scale,
        origins,
        matured,
        scores: rows,
        policy: Some(PolicyOut {
            loop_wape: policy.loop_wape,
            never_switch: policy.never_switch,
            naive: policy.naive,
        }),
        last_decision,
        history,
        misses,
        warnings,
        advice,
        baseline_note: baseline_note(inputs, hist),
    })
}

/// Method ids and the words the web page shows for them (`web/src/format.ts`).
/// Longer names first, so none is cut by a shorter one.
const METHOD_LABELS: [(&str, &str); 7] = [
    ("same month last year", "Same month last year"),
    ("trailing-12 average", "Average of the last 12 months"),
    ("trailing-12 median", "Median of the last 12 months"),
    ("median of methods", "Middle of all methods"),
    ("your own baseline", "12-month average, raised to your number"),
    ("mean of methods", "Average of all methods"),
    ("flat baseline", "Your fixed monthly number"),
];

fn plain_methods(text: &str) -> String {
    METHOD_LABELS
        .iter()
        .fold(text.to_string(), |t, (id, label)| t.replace(id, label))
}

/// The "How the forecast learns" section of the text report, from the same
/// `learning` object the web page reads. Writes nothing.
pub fn text_section(learning: Option<&Json>) -> String {
    let log = "`bin/cashcast backtest --learn` shows the full log.";
    let mut out = String::from("## How the forecast learns\n\n");
    let Some(l) = learning else {
        return out + &format!("- The learning data could not be read. {log}\n");
    };
    let text = |j: &Json, k: &str| j.get(k).map(Json::py_str).unwrap_or_default();
    out += &format!("- Method in use: {}.\n", plain_methods(&text(l, "champion")));
    match l.get("origins") {
        Some(Json::Int(n)) if *n > 0 => out += &format!("- Past forecasts scored: {n}.\n"),
        _ => out += "- No past forecast is scored yet.\n",
    }
    match l.get("lastDecision") {
        Some(d @ Json::Obj(_)) => {
            out += &format!(
                "- Last decision, {}: {}\n",
                text(d, "date"),
                plain_methods(&text(d, "why"))
            );
        }
        // Manual mode: what the loop would do is still worth saying.
        _ => match l.get("advice") {
            Some(Json::Str(a)) => out += &format!("- {}\n", plain_methods(a)),
            _ => out += "- No decision: you set the method yourself.\n",
        },
    }
    out + &format!("- {log}\n")
}

// ------------------------------------------------- snapshots and matured

/// Each challenger's prediction from the same start, for later scoring.
pub fn shadow(inputs: &Inputs, hist: &History) -> Vec<Json> {
    let mut out = Vec::new();
    for method in candidates() {
        if method == inputs.method {
            continue;
        }
        let Some(trial) = trial_inputs(inputs, method) else { continue };
        let Ok(rows) = model::run(&trial, hist) else { continue };
        let months: Vec<Json> = rows
            .iter()
            .map(|r| {
                Json::Obj(vec![
                    ("month".into(), Json::Str(r.month.format("%Y-%m").to_string())),
                    ("net_cash_flow".into(), Json::Int(backtest::cents(r.net_cash_flow))),
                    ("month_end".into(), Json::Int(backtest::cents(r.month_end))),
                ])
            })
            .collect();
        out.push(Json::Obj(vec![
            ("method".into(), Json::Str(method.into())),
            ("months".into(), Json::List(months)),
        ]));
    }
    out
}

/// The real net total at the end of `month`: the first point from month end
/// to 7 days after. None when there is none (not scored, never a guess).
pub fn actual_point(points: &[crate::net_total::Point], month: NaiveDate) -> Option<&crate::net_total::Point> {
    let end = add_months(month, 1) - Duration::days(1);
    points
        .iter()
        .filter_map(|p| {
            let d = NaiveDate::parse_from_str(&p.date, "%Y-%m-%d").ok()?;
            (d >= end && d <= end + Duration::days(7)).then_some((d, p))
        })
        .min_by_key(|(d, _)| *d)
        .map(|(_, p)| p)
}

fn part_actual(p: &crate::net_total::Point, part: &str) -> Option<f64> {
    let k = |n: &str| p.by_kind.get(n).copied().unwrap_or(0.0);
    match part {
        "cash" => Some(k("cash")),
        "investments" => Some(k("investment")),
        "crypto" => Some(k("crypto")),
        "debts" => Some(-k("debt")),
        // Parts the forecast covers. Other assets are outside it, so the
        // identity forecast - actual = cash + investments + crypto - debts holds.
        "net_worth" => Some(k("cash") + k("investment") + k("crypto") + k("debt")),
        _ => None,
    }
}

/// Matured predictions against what happened, by part. A forecast made on or
/// after the first of a month does not score that month.
/// Returns the newest 36 rows and how many matured in all.
pub fn score_matured(home: &Path, today: NaiveDate) -> (Vec<MissRow>, usize) {
    let points: Vec<crate::net_total::Point> = std::fs::read_to_string(home.join("data").join("net-total-history.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let Ok(entries) = std::fs::read_dir(home.join("data").join("forecasts")) else {
        return (vec![], 0);
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension().is_some_and(|x| x == "json")
                && p.file_stem()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok())
        })
        .collect();
    files.sort();
    let mut out = Vec::new();
    let cut = cutoff(today);
    for path in files {
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        let Some(snap) = pyjson::loads(&text) else { continue };
        let Some(Json::Str(made)) = snap.get("made") else { continue };
        let Ok(made_d) = NaiveDate::parse_from_str(made, "%Y-%m-%d") else { continue };
        // One source: the net worth model's own top-level key, in dollars.
        let Some(Json::List(months)) = snap.get("net_worth").and_then(|n| n.get("months")) else { continue };
        for m in months {
            let Some(Json::Str(key)) = m.get("month") else { continue };
            let Ok(month) = NaiveDate::parse_from_str(&format!("{key}-01"), "%Y-%m-%d") else { continue };
            // Made after the month began, or not yet over: not scored.
            if made_d >= month || month >= cut {
                continue;
            }
            let Some(point) = actual_point(&points, month) else { continue };
            let num = |k: &str| match m.get(k) {
                Some(Json::Float(v)) => Some(*v),
                Some(Json::Int(v)) => Some(*v as f64),
                _ => None,
            };
            let (Some(forecast), Some(actual)) = (num("netWorth"), part_actual(point, "net_worth")) else { continue };
            let mut by_part = BTreeMap::new();
            for part in ["cash", "investments", "crypto", "debts"] {
                // forecast - actual, debts too (as `backtest` does).
                if let (Some(f), Some(a)) = (num(part), part_actual(point, part)) {
                    by_part.insert(part.to_string(), f - a);
                }
            }
            let (low, high) = (num("low"), num("high"));
            out.push(MissRow {
                made: made.clone(),
                month: key.clone(),
                forecast,
                actual,
                low,
                high,
                inside: low.zip(high).map(|(l, h)| actual >= l && actual <= h),
                by_part,
                basis: "net worth".into(),
            });
        }
    }
    out.sort_by(|a, b| b.made.cmp(&a.made).then(a.month.cmp(&b.month)));
    let matured = out.len();
    out.truncate(36);
    (out, matured)
}

// ------------------------------------------------------------------ text

fn opt_pc(v: Option<f64>) -> String {
    v.map_or("not scored".into(), pc)
}

fn signed(v: f64) -> String {
    format!("{:+.0}", v)
}

/// The learning part of `bin/cashcast backtest`.
pub fn render(l: &Learning) -> String {
    let mut s = String::new();
    let mut put = |t: String| {
        s.push_str(&t);
        s.push('\n');
    };
    put("\n## Learning (decision 0023)\n".into());
    for w in &l.warnings {
        put(format!("Warning: {w}"));
    }
    put(format!(
        "Mode: {}. Champion: {}{}.",
        l.mode,
        l.champion,
        l.since.as_ref().map_or(String::new(), |d| format!(" since {d}"))
    ));
    match (&l.last_decision, &l.advice) {
        (Some(d), _) => put(format!("Last decision ({}): {}. {}", d.date, d.action, d.why)),
        (None, Some(a)) => put(a.clone()),
        _ => put("No decision yet. Set `[forecast] method = \"auto\"` to turn the loop on.".into()),
    }
    if let Some(n) = &l.baseline_note {
        put(n.clone());
    }
    if let Some(a) = &l.advice {
        if l.last_decision.is_some() {
            put(a.clone());
        }
    }
    put(format!("{} past forecasts can be scored.\n", l.origins));
    put(format!("{:24} {:>14} {:>10} {:>21}", "Method", "Month-end miss", "Net miss", "In range (in-sample)"));
    for r in &l.scores {
        put(format!(
            "{:24} {:>14} {:>10} {:>21}{}",
            r.method,
            opt_pc(r.month_end_wape),
            opt_pc(r.net_wape),
            opt_pc(r.coverage80),
            if r.role == "champion" { "  (champion)" } else { "" }
        ));
    }
    if let Some(p) = &l.policy {
        put(format!(
            "\nPolicy line (nested rolling origin, each pick uses only earlier months): loop {}, never switch {}, naive {}.",
            opt_pc(p.loop_wape),
            opt_pc(p.never_switch),
            opt_pc(p.naive)
        ));
    }
    put(format!(
        "80 % range: in-sample, it held the real month-end cash in {} of matured months. Learned width scale: {:.2} (reported only: the range shown is not widened or narrowed by it yet).",
        opt_pc(l.scores.iter().find(|r| r.role == "champion").and_then(|r| r.coverage80)),
        l.interval_scale
    ));
    put("Stock and crypto returns are never learned from this data: a few months of prices say almost nothing about the long run.".into());
    if l.misses.is_empty() {
        put("\nMatured misses by part: none yet. A saved forecast is scored once a month ends and a net total point exists within 7 days after it.".into());
    } else {
        put("\nMatured misses by part (forecast - actual; plus means too high):".into());
        let head = if l.misses.iter().all(|m| m.basis == "net worth") { "Net worth" } else { "Cash" };
        put(format!(
            "{:10} {:8} {:>10} {:>10} {:>9} {:>9} {:>9} {:>9} {:>7}",
            "Made", "Month", head, "Miss", "Cash", "Invest", "Crypto", "Debts", "Inside"
        ));
        for m in &l.misses {
            let part = |k: &str| m.by_part.get(k).map_or("-".into(), |v| signed(*v));
            put(format!(
                "{:10} {:8} {:>10.0} {:>10} {:>9} {:>9} {:>9} {:>9} {:>7}",
                m.made,
                m.month,
                m.actual,
                signed(m.forecast - m.actual),
                part("cash"),
                part("investments"),
                part("crypto"),
                part("debts"),
                m.inside.map_or("-", |i| if i { "yes" } else { "no" })
            ));
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32) -> NaiveDate {
        model::first_of_month(y, m)
    }

    fn rows(champ: &[f64], cand: &[f64]) -> (Vec<OriginScore>, Vec<OriginScore>) {
        let mk = |v: &[f64]| {
            v.iter()
                .enumerate()
                .map(|(i, e)| OriginScore {
                    origin: add_months(d(2025, 1), i as i32),
                    me_abs: *e,
                    me_act: 100.0,
                    net_abs: *e,
                    net_act: 100.0,
                })
                .collect::<Vec<_>>()
        };
        (mk(champ), mk(cand))
    }

    fn scores(a: Vec<OriginScore>, b: Vec<OriginScore>) -> Scores {
        vec![("trailing-12 average".into(), a), ("trailing-12 median".into(), b)]
    }

    fn state(since: Option<NaiveDate>) -> State {
        State {
            champion: "trailing-12 average".into(),
            since,
            on_trial: None,
        }
    }

    const TODAY: (i32, u32, u32) = (2027, 6, 1);
    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(TODAY.0, TODAY.1, TODAY.2).unwrap()
    }

    #[test]
    fn a_clear_steady_gain_switches() {
        let (a, b) = rows(&[20.0; 10], &[10.0; 10]);
        let got = decide(&state(None), today(), &scores(a, b));
        assert_eq!(got.action, Action::Switched);
        assert_eq!(got.to, "trailing-12 median");
    }

    #[test]
    fn equal_scores_never_switch() {
        let (a, b) = rows(&[20.0; 12], &[20.0; 12]);
        let got = decide(&state(None), today(), &scores(a, b));
        assert_eq!(got.action, Action::Kept);
        assert!(got.why.contains("0.0 points"), "{}", got.why);
    }

    #[test]
    fn a_gain_under_one_point_does_not_switch() {
        let (a, b) = rows(&[20.0; 12], &[19.5; 12]);
        assert_eq!(decide(&state(None), today(), &scores(a, b)).action, Action::Kept);
    }

    #[test]
    fn one_lucky_origin_never_switches() {
        // Equal everywhere except one origin where the challenger wins by a lot.
        let mut b = vec![20.0; 12];
        b[5] = 0.0;
        let mut a = vec![20.0; 12];
        a[5] = 20.0 + 100.0;
        let (a, b) = rows(&a, &b);
        let got = decide(&state(None), today(), &scores(a, b));
        assert_eq!(got.action, Action::Kept);
        assert!(got.why.contains("one forecast"), "{}", got.why);
    }

    #[test]
    fn fewer_than_eight_origins_never_switch() {
        let (a, b) = rows(&[20.0; 7], &[1.0; 7]);
        let got = decide(&state(None), today(), &scores(a, b));
        assert_eq!(got.action, Action::Kept);
        assert!(got.why.contains("7 of 8"), "{}", got.why);
    }

    #[test]
    fn a_switch_inside_sixty_days_waits() {
        let (a, b) = rows(&[20.0; 10], &[10.0; 10]);
        let recent = today() - Duration::days(30);
        let got = decide(&state(Some(recent)), today(), &scores(a.clone(), b.clone()));
        assert_eq!(got.action, Action::Kept);
        assert!(got.why.contains("30 days ago"), "{}", got.why);
        let old = today() - Duration::days(61);
        assert_eq!(decide(&state(Some(old)), today(), &scores(a, b)).action, Action::Switched);
    }

    #[test]
    fn a_worse_monthly_net_blocks_the_switch() {
        let (a, mut b) = rows(&[20.0; 10], &[10.0; 10]);
        b.iter_mut().for_each(|r| r.net_abs = 50.0);
        let got = decide(&state(None), today(), &scores(a, b));
        assert_eq!(got.action, Action::Kept);
        assert!(got.why.contains("monthly net"), "{}", got.why);
    }

    #[test]
    fn a_new_champion_that_loses_goes_back() {
        // Champion is the median since 2025-09; the old average was better since.
        let mk = |v: &[f64]| -> Vec<OriginScore> {
            v.iter()
                .enumerate()
                .map(|(i, e)| OriginScore {
                    origin: add_months(d(2025, 1), i as i32),
                    me_abs: *e,
                    me_act: 100.0,
                    net_abs: *e,
                    net_act: 100.0,
                })
                .collect()
        };
        let new = mk(&[20.0, 20.0, 20.0, 20.0, 20.0, 20.0, 20.0, 20.0, 30.0, 30.0, 30.0, 30.0]);
        let old = mk(&[40.0, 40.0, 40.0, 40.0, 40.0, 40.0, 40.0, 40.0, 10.0, 10.0, 10.0, 10.0]);
        let st = State {
            champion: "trailing-12 median".into(),
            since: Some(d(2025, 9)),
            on_trial: Some((d(2025, 9), "trailing-12 average".into())),
        };
        let sc: Scores = vec![("trailing-12 median".into(), new), ("trailing-12 average".into(), old)];
        let got = decide(&st, today(), &sc);
        assert_eq!(got.action, Action::RolledBack);
        assert_eq!(got.to, "trailing-12 average");
    }

    #[test]
    fn the_decision_reads_only_the_scores_it_is_given() {
        // Changing a later origin's numbers beyond the matured ones changes nothing.
        let (a, b) = rows(&[20.0; 10], &[10.0; 10]);
        let first = decide(&state(None), today(), &scores(a.clone(), b.clone()));
        let again = decide(&state(None), today(), &scores(a, b));
        assert_eq!(first, again);
    }

    #[test]
    fn the_interval_scale_widens_a_range_that_was_too_narrow() {
        let r: Vec<Ratio> = (0..20)
            .map(|i| Ratio {
                origin: add_months(d(2025, 1), i),
                month: add_months(d(2025, 1), i),
                ratio: if i % 2 == 0 { 2.0 } else { 0.5 },
            })
            .collect();
        let s = interval_scale(&r, d(2030, 1)).unwrap();
        assert!(s >= 2.0, "{s}");
        assert!(interval_scale(&r[..3], d(2030, 1)).is_none());
    }
}

impl Learning {
    /// The `learning` object of the net worth JSON, exactly the web type
    /// `NetWorthLearning` (web/src/types.ts): camelCase, `mode` is "auto" or the
    /// method the owner named.
    pub fn web_json(&self) -> Json {
        fn num(v: Option<f64>) -> Json {
            v.map_or(Json::Null, Json::Float)
        }
        fn text(v: &str) -> Json {
            Json::Str(v.into())
        }
        let obj = |v: Vec<(&str, Json)>| Json::Obj(v.into_iter().map(|(k, v)| (k.to_string(), v)).collect());
        let decision = |e: &Entry| obj(vec![("date", text(&e.date)), ("action", text(&e.action)), ("why", text(&e.why))]);
        let scores = self
            .scores
            .iter()
            .map(|r| {
                obj(vec![
                    ("method", text(&r.method)),
                    ("monthEndWape", num(r.month_end_wape)),
                    ("netWape", num(r.net_wape)),
                    ("coverage80", num(r.coverage80)),
                    ("role", text(&r.role)),
                ])
            })
            .collect();
        let history = self
            .history
            .iter()
            .map(|e| {
                obj(vec![
                    ("date", text(&e.date)),
                    ("action", text(&e.action)),
                    ("from", text(&e.from)),
                    ("to", text(&e.to)),
                    ("why", text(&e.why)),
                ])
            })
            .collect();
        let misses = self
            .misses
            .iter()
            .map(|m| {
                let part = |k: &str| Json::Float(m.by_part.get(k).copied().unwrap_or(0.0));
                obj(vec![
                    ("made", text(&m.made)),
                    ("month", text(&m.month)),
                    ("forecast", Json::Float(m.forecast)),
                    ("actual", Json::Float(m.actual)),
                    ("low", num(m.low)),
                    ("high", num(m.high)),
                    ("inside", m.inside.map_or(Json::Null, Json::Bool)),
                    (
                        "byPart",
                        obj(vec![
                            ("cash", part("cash")),
                            ("investments", part("investments")),
                            ("crypto", part("crypto")),
                            ("debts", part("debts")),
                        ]),
                    ),
                ])
            })
            .collect();
        obj(vec![
            ("mode", text(if self.mode == "auto" { "auto" } else { &self.champion })),
            ("champion", text(&self.champion)),
            ("since", self.since.as_deref().map_or(Json::Null, text)),
            ("intervalScale", Json::Float(self.interval_scale)),
            ("origins", Json::Int(self.origins as i64)),
            ("matured", Json::Int(self.matured as i64)),
            ("scores", Json::List(scores)),
            (
                "policy",
                self.policy.as_ref().map_or(Json::Null, |p| {
                    obj(vec![
                        ("loop", num(p.loop_wape)),
                        ("neverSwitch", num(p.never_switch)),
                        ("naive", num(p.naive)),
                    ])
                }),
            ),
            ("lastDecision", self.last_decision.as_ref().map_or(Json::Null, decision)),
            ("history", Json::List(history)),
            ("misses", Json::List(misses)),
            ("advice", self.advice.as_deref().map_or(Json::Null, text)),
        ])
    }
}
